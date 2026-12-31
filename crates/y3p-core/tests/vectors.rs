//! The test vectors in `vectors/`, in both directions: read what is there, and write it again
//! from its values. vectors/README.md explains the files, and `crates/y3p-vectors` writes them.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::integer_division,
    clippy::panic,
    clippy::string_slice,
    clippy::unwrap_used
)]

#[path = "../../y3p-vectors/src/notation.rs"]
mod notation;
#[path = "../../y3p-vectors/src/run.rs"]
mod run;

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use hkdf::Hkdf;
use hmac::{EagerHash, Hmac, KeyInit, Mac};
use serde_json::{Map, Value as Json, json};
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
use y3p_core::cbor::{Value, compare, decode, encode};
use y3p_core::crypto::{
    HashSetting, LockKey, MasterPassword, RecoveryCode, SecretKey, VaultKey, derive, seal,
};
use y3p_core::test_tools::{
    example_lock, pairing_from_contents, password_bytes, storage_update_from_contents,
};
use y3p_core::{
    Algorithm, Answers, ClockReport, Credential, DeviceId, EntryId, Env, Error, Field, KeysToWrap,
    Kit, LocalPurpose, NewHeader, Notes, OtpSettings, Pairing, Report, Saved, SavedState, Seen,
    Shared, Slots, Stamp, Storage, StoredFile, Vault, VaultId, content_digest, decode_body,
    encode_body, fingerprint, open_file, open_local, open_with_passkey, random_symbols,
    read_header, read_kit, read_pairing, read_storage_update, seal_file, seal_local, totp,
    unwrap_password, unwrap_recovery, write_kit, write_pairing, write_storage_update,
};

use crate::notation::{bytes, unhex, value};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// One test for each area. WebAssembly has no file system, so the files are built in.
macro_rules! areas {
    ($($test:ident: $file:literal,)*) => {
        #[cfg(not(target_arch = "wasm32"))]
        const FILES: &[&str] = &[$($file),*];

        $(
            #[test]
            fn $test() {
                let text = include_str!(concat!("../../../vectors/", $file, ".json"));
                check_all(text, check::$test);
            }
        )*
    };
}

areas! {
    cbor: "cbor",
    nfkc: "nfkc",
    kit: "kit",
    one_time_code: "totp",
    password_slot: "password-slot",
    recovery_slot: "recovery-slot",
    slots: "slots",
    file: "file",
    pairing: "pairing",
    storage_update: "storage-update",
    local_secret: "local-secret",
    passkey: "passkey",
    body: "body",
    fields: "fields",
    merge: "merge",
    erase: "erase",
    split: "split",
}

/// The areas about an open vault. The same code that wrote the results gets them again.
macro_rules! vaults {
    ($($test:ident: $file:literal,)*) => {
        #[cfg(not(target_arch = "wasm32"))]
        const VAULTS: &[&str] = &[$($file),*];

        $(
            #[test]
            fn $test() {
                run_all($file, include_str!(concat!("../../../vectors/", $file, ".json")));
            }
        )*
    };
}

vaults! {
    site_passkey: "site-passkey",
    clock: "clock",
    edit: "edit",
    lock: "lock",
    key_search: "key-search",
    remember: "remember",
    round: "round",
    restore: "restore",
    upload: "upload",
    comparing: "compare",
    copy: "copy",
}

fn run_all(area: &str, text: &str) {
    let json: Json = serde_json::from_str(text).unwrap();
    assert_eq!(json["format"], "0002");
    let cases = json["cases"].as_array().unwrap();
    let mut names = BTreeSet::new();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        assert!(names.insert(name), "two cases are named {name}");
        let result = run::run(area, case["input"].clone()).unwrap();
        assert_eq!(result, case["expect"], "{name}");
    }
    assert!(!names.is_empty());
}

/// `sync.json` is about storage, which the core knows nothing of: the extension tests it.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn every_file_has_a_test() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../vectors");
    let files = std::fs::read_dir(folder).unwrap();
    let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    let found: BTreeSet<_> = names
        .filter(|name| name != "README.md" && name != "sync.json")
        .collect();
    let tested = FILES
        .iter()
        .chain(VAULTS)
        .map(|name| format!("{name}.json"));
    assert_eq!(found, tested.collect());
}

/// What a case has that no check has asked for yet.
struct Case {
    input: Map<String, Json>,
    expect: Map<String, Json>,
    /// The files of all cases, by name.
    files: BTreeMap<String, String>,
}

/// Runs the check for every case. Everything in a case must be used.
fn check_all(text: &str, check: fn(&mut Case)) {
    let area: Json = serde_json::from_str(text).unwrap();
    assert_eq!(area["format"], "0002");
    let cases = area["cases"].as_array().unwrap();
    assert!(!cases.is_empty());
    let file = |case: &Json| {
        let file = case["expect"]["file"].as_str()?.to_owned();
        Some((case["name"].as_str().unwrap().to_owned(), file))
    };
    let mut case = Case {
        input: Map::new(),
        expect: Map::new(),
        files: cases.iter().filter_map(file).collect(),
    };
    let mut names = BTreeSet::new();
    for each in cases {
        let name = each["name"].as_str().unwrap();
        // Shown only if the test fails.
        println!("{name}");
        assert!(names.insert(name), "two cases have this name");
        assert_eq!(each.as_object().unwrap().len(), 3);
        case.input = each["input"].as_object().unwrap().clone();
        case.expect = each["expect"].as_object().unwrap().clone();
        check(&mut case);
        let left: Vec<_> = case.input.keys().chain(case.expect.keys()).collect();
        assert!(left.is_empty(), "nothing has used {left:?}");
    }
}

impl Case {
    fn has(&self, name: &str) -> bool {
        self.input.contains_key(name)
    }

    fn input(&mut self, name: &str) -> Json {
        self.input.remove(name).expect(name)
    }

    fn input_text(&mut self, name: &str) -> String {
        text(&self.input(name))
    }

    fn input_number(&mut self, name: &str) -> u64 {
        number(&self.input(name))
    }

    fn input_bytes(&mut self, name: &str) -> Vec<u8> {
        let json = self.input(name);
        self.bytes(&json)
    }

    fn input_array<const N: usize>(&mut self, name: &str) -> [u8; N] {
        self.input_bytes(name).try_into().unwrap()
    }

    fn expect(&mut self, name: &str) -> Json {
        self.expect.remove(name).expect(name)
    }

    fn expect_bytes(&mut self, name: &str) -> Vec<u8> {
        let json = self.expect(name);
        self.bytes(&json)
    }

    fn bytes(&self, json: &Json) -> Vec<u8> {
        bytes(json, &|name| unhex(&self.files[name]))
    }

    /// Compares bytes without printing them all.
    fn same(&mut self, name: &str, found: impl AsRef<[u8]>) {
        assert!(self.expect_bytes(name) == found.as_ref(), "another {name}");
    }

    /// The result, or `None` if it is the error that the case expects.
    fn result<T>(&mut self, result: Result<T, Error>) -> Option<T> {
        match (self.expect.remove("error"), result) {
            (Some(error), Err(found)) => {
                assert_eq!(error, format!("{found:?}"));
                None
            }
            (Some(error), Ok(_)) => panic!("{error} expected"),
            (None, result) => Some(result.unwrap()),
        }
    }

    fn vault_key(&mut self) -> Result<VaultKey, Error> {
        VaultKey::from_bytes(&self.input_bytes("vault_key"))
    }

    fn vault(&mut self) -> VaultId {
        VaultId(self.input_array("vault_id"))
    }

    fn device(&mut self) -> DeviceId {
        DeviceId(self.input_array("device_id"))
    }

    fn stamp(&mut self) -> Stamp {
        Stamp {
            tick: self.input_number("tick"),
            device: self.device(),
        }
    }
}

/// What a caller does whose texts can have unpaired surrogates.
fn text_of(units: &[u8]) -> Result<String, Error> {
    let units = units
        .chunks(2)
        .map(|unit| u16::from_be_bytes([unit[0], unit[1]]));
    String::from_utf16(&units.collect::<Vec<_>>()).map_err(|_| Error::InvalidValue)
}

fn text(json: &Json) -> String {
    match json {
        Json::Array(parts) => parts.iter().map(text).collect(),
        Json::Object(part) => {
            let times = part["times"].as_u64().unwrap().try_into().unwrap();
            text(&part["repeat"]).repeat(times)
        }
        _ => json.as_str().unwrap().to_owned(),
    }
}

/// A small number, or a string with a large one.
fn number(json: &Json) -> u64 {
    json.as_u64()
        .unwrap_or_else(|| json.as_str().unwrap().parse().unwrap())
}

/// Gives the random bytes that a case lists, and must give all of them.
struct Listed(Vec<u8>);

impl Env for Listed {
    fn now_ms(&self) -> u64 {
        panic!("nothing here depends on the time")
    }

    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
        let rest = self.0.split_off(out.len());
        out.clone_from_slice(&self.0);
        self.0 = rest;
        Ok(())
    }
}

impl Drop for Listed {
    fn drop(&mut self) {
        assert!(self.0.is_empty() || std::thread::panicking());
    }
}

/// A device that no contents name.
const NOBODY: DeviceId = DeviceId([0; 8]);

/// Shared contents, through a body with empty notes.
fn read_shared(json: &Json) -> Shared {
    let Some(mut pairs) = value(json).into_map() else {
        panic!("not a map");
    };
    let notes = json!({ "1": [], "2": [], "3": "0", "4": "0" });
    pairs.push((5, value(&notes)));
    let body = encode(&Value::Map(pairs)).unwrap();
    let (shared, _) = decode_body(&body, 1, NOBODY).unwrap();
    // It writes the same again.
    let again = encode_body(&shared, &Notes::default(), NOBODY).unwrap();
    assert_eq!(*again, *body);
    shared
}

fn read_list(json: &Json) -> Seen {
    let mut list = Seen::default();
    for pair in json.as_array().unwrap() {
        list.add(&Stamp {
            tick: number(&pair[1]),
            device: read_device(&pair[0]),
        });
    }
    list
}

fn read_stamp(json: &Json) -> Stamp {
    Stamp {
        tick: number(&json[0]),
        device: read_device(&json[1]),
    }
}

fn read_device(json: &Json) -> DeviceId {
    let id = value(json).into_bytes().unwrap();
    DeviceId(id[..].try_into().unwrap())
}

/// The slots of a file, which always has both known types, with this one in it.
fn slots_with(slot: &[u8]) -> Slots {
    let other = if slot[0] == 1 {
        // An empty recovery slot.
        [&[2][..], &[0; 16], &1_u64.to_be_bytes(), &[0; 12]].concat()
    } else {
        let head = [
            &[1][..],
            &[0; 16],
            &1_u64.to_be_bytes(),
            &[0; 8],
            &[0, 0, 0, 185],
        ];
        [&head.concat()[..], &[1], &[0; 184]].concat()
    };
    let mut slots = [slot, &other];
    slots.sort_by_key(|slot| slot[0]);
    Slots::from_bytes(&slots.concat()).unwrap()
}

/// Slots of a whole file, also over 256 KiB: then they can only come from merging.
fn any_slots(bytes: &[u8]) -> Slots {
    let mut rest = bytes;
    let mut known = vec![];
    let mut unknown = vec![];
    while !rest.is_empty() {
        let length = u32::from_be_bytes(rest[33..37].try_into().unwrap());
        let slot = &rest[..37 + usize::try_from(length).unwrap()];
        rest = &rest[slot.len()..];
        if [1, 2].contains(&slot[0]) {
            known.extend(slot);
        } else {
            unknown.push(slot);
        }
    }
    let mut slots = Slots::from_bytes(&known).unwrap();
    for slot in unknown {
        // Type 0 comes before the known ones.
        let parts = if slot[0] == 0 {
            [slot, &known]
        } else {
            [&known, slot]
        };
        slots = slots.merge(&Slots::from_bytes(&parts.concat()).unwrap());
    }
    assert!(slots.to_bytes() == bytes);
    slots
}

/// Needs no random bytes, and it is always 1970-01-01.
struct Midnight;

impl Env for Midnight {
    fn now_ms(&self) -> u64 {
        0
    }

    fn fill_random(&mut self, _: &mut [u8]) -> Result<(), Error> {
        Err(Error::RandomFailed)
    }
}

/// The checks of each area.
mod check {
    use super::*;

    pub fn cbor(case: &mut Case) {
        if case.has("utf16") {
            let text = text_of(&case.input_bytes("utf16"));
            if let Some(text) = case.result(text) {
                case.same("cbor", &**encode(&Value::Text(text)).unwrap());
            }
            return;
        }
        if case.has("a") {
            let order = compare(&value(&case.input("a")), &value(&case.input("b")));
            let order = match order {
                Ordering::Less => "less",
                Ordering::Equal => "equal",
                Ordering::Greater => "greater",
            };
            return assert_eq!(case.expect("order"), order);
        }
        let bytes = case.input_bytes("cbor");
        let Some(read) = case.result(decode(&bytes)) else {
            return;
        };
        assert!(**encode(&read).unwrap() == bytes);
        // The largest input has no value in its case.
        if let Some(expect) = case.expect.remove("value") {
            assert!(read == value(&expect), "another value");
            assert!(**encode(&value(&expect)).unwrap() == bytes);
        }
    }

    pub fn nfkc(case: &mut Case) {
        let text = if case.has("utf16") {
            text_of(&case.input_bytes("utf16"))
        } else {
            Ok(case.input_text("text"))
        };
        let password = text.and_then(|text| MasterPassword::new(&text));
        if let Some(password) = case.result(password) {
            case.same("password_bytes", password_bytes(&password));
        }
    }

    pub fn kit(case: &mut Case) {
        if case.has("random") {
            let mut random = Listed(case.input_bytes("random"));
            let id = random_symbols::<4>(&mut random).unwrap();
            return assert_eq!(case.expect("kit_id"), *id);
        }
        let read = |code: &str| {
            read_kit(code).map(|kit| match kit {
                Kit::Normal(code) => (1, code.as_bytes().to_vec()),
                Kit::Strict(secret) => (2, secret.as_bytes().to_vec()),
            })
        };
        if case.has("code") {
            let code = case.input_text("code");
            if let Some((kind, key)) = case.result(read(&code)) {
                assert_eq!(case.expect("type"), kind);
                case.same("key", key);
            }
            return;
        }
        let (kind, key) = (case.input_number("type"), case.input_bytes("key"));
        let kit = match kind {
            1 => RecoveryCode::from_bytes(&key).map(Kit::Normal),
            2 => SecretKey::from_bytes(&key).map(Kit::Strict),
            // The core has no name for others, so its caller refuses them.
            _ => Err(Error::InvalidValue),
        };
        let Some(kit) = case.result(kit) else {
            return;
        };
        let hashed = case.expect_bytes("hashed");
        case.same("checksum", &Sha256::digest(&hashed)[..2]);
        assert!(hashed.ends_with(&key));
        let code = write_kit(&kit);
        assert_eq!(case.expect("code"), *code);
        assert_eq!(read(&code), Ok((kind, key)));
    }

    pub fn one_time_code(case: &mut Case) {
        // The core has no greater number, so its caller refuses it.
        let time = case.input_text("time_ms").parse();
        let time = time.map_err(|_| Error::InvalidValue);
        if case.has("shared") {
            let shared = read_shared(&case.input("shared"));
            let id = EntryId(case.input_array("id"));
            if let Some(code) = case.result(shared.code(id, time.unwrap())) {
                assert_eq!(case.expect("code"), *code.code);
                assert_eq!(case.expect("seconds_left"), code.valid_seconds);
            }
            return;
        }
        let secret = case.input_bytes("secret");
        let algorithm = match case.input_number("algorithm") {
            1 => Some(Algorithm::Sha1),
            2 => Some(Algorithm::Sha256),
            3 => Some(Algorithm::Sha512),
            // The core has no name for others, so its caller refuses them.
            _ => None,
        };
        let digits = case.input_number("digits").try_into().unwrap();
        let period = case.input_number("period").try_into().unwrap();
        let settings = algorithm.map(|algorithm| OtpSettings {
            secret: secret.clone().into(),
            algorithm,
            digits,
            period,
        });
        let code = settings.ok_or(Error::InvalidValue);
        let code = code.and_then(|settings| totp(&settings, time?));
        let Some((code, left)) = case.result(code) else {
            return;
        };
        assert_eq!(case.expect("code"), *code);
        assert_eq!(case.expect("seconds_left"), left);

        fn mac<D: EagerHash>(secret: &[u8], counter: u64) -> Vec<u8> {
            let mac = Hmac::<D>::new_from_slice(secret).unwrap();
            let mac = mac.chain_update(counter.to_be_bytes()).finalize();
            mac.into_bytes().to_vec()
        }
        let counter = number(&case.expect("counter"));
        assert_eq!(counter, time.unwrap() / 1000 / u64::from(period));
        let mac = match algorithm.unwrap() {
            Algorithm::Sha1 => mac::<Sha1>(&secret, counter),
            Algorithm::Sha256 => mac::<Sha256>(&secret, counter),
            Algorithm::Sha512 => mac::<Sha512>(&secret, counter),
        };
        let offset = usize::from(mac[mac.len() - 1] % 16);
        assert_eq!(case.expect("offset"), offset);
        let found = u32::from_be_bytes(mac[offset..][..4].try_into().unwrap()) % (1 << 31);
        assert_eq!(case.expect("number"), found);
        assert!(format!("{found:08}").ends_with(&*code) || found >= 100_000_000);
        case.same("mac", mac);
    }

    /// The values between what the user has and the slot. `ikm` is the hash and the secret key,
    /// or the recovery code.
    fn wrapping(
        case: &mut Case,
        name: &str,
        ikm: &[u8],
        random: (&[u8], [u8; 24]),
        vault: VaultId,
    ) {
        let (salt, nonce) = random;
        let (root, hkdf) = Hkdf::<Sha256>::extract(Some(salt), ikm);
        case.same("root", root);
        let key = |use_: &str| {
            let label = format!("y3p/1/{name}/{use_}");
            let mut key = [0; 32];
            hkdf.expand(&[label.as_bytes(), &vault.0].concat(), &mut key)
                .unwrap();
            key
        };
        case.same("wrap", key("wrap"));
        case.same("check", key("check"));
        let aad = case.expect_bytes("aad");
        let keys = [case.input_bytes("vault_key"), case.input_bytes("lock_key")].concat();
        let wrapped = seal(&key("wrap"), &nonce, &aad, &keys).unwrap();
        case.same("wrapped_keys", wrapped);
    }

    pub fn password_slot(case: &mut Case) {
        let vault = case.vault();
        let password = MasterPassword::new(&case.input_text("password"));
        let secret = SecretKey::from_bytes(&case.input_bytes("secret_key"));
        let credential = password.and_then(|password| Ok((password, secret?)));
        if case.has("slot") {
            let slots = slots_with(&case.input_bytes("slot"));
            let slot = slots.password().unwrap();
            let key = credential
                .and_then(|(password, secret)| unwrap_password(vault, slot, &password, &secret));
            assert!(case.result(key).is_none());
            return;
        }

        let (password, secret) = credential.unwrap();
        let stamp = case.stamp();
        let setting = match case.input_number("setting") {
            1 => HashSetting::Standard,
            _ => HashSetting::LowMemory,
        };
        let hash_salt = case.input_bytes("hash_salt");
        let (salt, nonce) = (case.input_bytes("slot_salt"), case.input_array("nonce"));
        let key = VaultKey::from_bytes(&unhex(case.input["vault_key"].as_str().unwrap())).unwrap();
        assert_eq!(SecretKey::of(vault, &key).as_bytes(), secret.as_bytes());
        let lock = LockKey::from_bytes(&unhex(case.input["lock_key"].as_str().unwrap())).unwrap();
        let keys = KeysToWrap {
            vault: &key,
            lock: &lock,
        };
        let mut slots = Slots::default();
        let random = &mut Listed([&hash_salt[..], &salt, &nonce].concat());
        slots
            .set_password(random, vault, stamp, &password, &secret, keys, setting)
            .unwrap();
        let slot = slots.to_bytes();
        case.same("slot", &slot);
        let slots = slots_with(&slot);
        let read = unwrap_password(vault, slots.password().unwrap(), &password, &secret);
        assert_eq!(read.unwrap().as_bytes(), key.as_bytes());

        let ikm = [&case.expect_bytes("hash")[..], secret.as_bytes()].concat();
        wrapping(case, "password", &ikm, (&salt, nonce), vault);
    }

    pub fn recovery_slot(case: &mut Case) {
        let vault = case.vault();
        let code = case.input("recovery_code");
        let code = (!code.is_null()).then(|| RecoveryCode::from_bytes(&case.bytes(&code)));
        if case.has("slot") {
            let slots = slots_with(&case.input_bytes("slot"));
            let slot = slots.recovery().unwrap();
            let key = code
                .unwrap()
                .and_then(|code| unwrap_recovery(vault, slot, &code));
            assert!(case.result(key).is_none());
            return;
        }

        let stamp = case.stamp();
        let code = code.transpose().unwrap();
        let mut slots = Slots::default();
        let Some(code) = code else {
            // Nothing in the slot needs the key.
            let key = VaultKey::from_bytes(&[0; 32]).unwrap();
            let keys = KeysToWrap {
                vault: &key,
                lock: &example_lock(),
            };
            slots
                .set_recovery(&mut Listed(vec![]), vault, stamp, None, keys)
                .unwrap();
            return case.same("slot", slots.to_bytes());
        };
        let (salt, nonce) = (case.input_bytes("slot_salt"), case.input_array("nonce"));
        let key = VaultKey::from_bytes(&unhex(case.input["vault_key"].as_str().unwrap())).unwrap();
        let lock = LockKey::from_bytes(&unhex(case.input["lock_key"].as_str().unwrap())).unwrap();
        let keys = KeysToWrap {
            vault: &key,
            lock: &lock,
        };
        let random = &mut Listed([&salt[..], &nonce].concat());
        slots
            .set_recovery(random, vault, stamp, Some(&code), keys)
            .unwrap();
        let slot = slots.to_bytes();
        case.same("slot", &slot);
        let slots = slots_with(&slot);
        let read = unwrap_recovery(vault, slots.recovery().unwrap(), &code);
        assert_eq!(read.unwrap().as_bytes(), key.as_bytes());
        wrapping(case, "recovery", code.as_bytes(), (&salt, nonce), vault);
    }

    pub fn slots(case: &mut Case) {
        let bytes = case.input_bytes("slots");
        let Some(slots) = case.result(Slots::from_bytes(&bytes)) else {
            return;
        };
        assert!(slots.to_bytes() == bytes);
        case.same("fingerprint", slots.fingerprint());
        // The core shows only the two known slots, so all of them are written here.
        let mut written = vec![];
        for json in case.expect("slots").as_array().unwrap() {
            let kind = u8::try_from(number(&json["type"])).unwrap();
            let contents = case.bytes(&json["contents"]);
            let stamp = Stamp {
                tick: number(&json["tick"]),
                device: DeviceId(
                    unhex(json["device_id"].as_str().unwrap())
                        .try_into()
                        .unwrap(),
                ),
            };
            let known = match kind {
                1 => slots.password(),
                2 => slots.recovery(),
                _ => None,
            };
            if let Some(slot) = known {
                assert_eq!((slot.stamp, &slot.contents), (stamp, &contents));
            }
            written.push(kind);
            written.extend(unhex(json["slot_id"].as_str().unwrap()));
            written.extend(stamp.tick.to_be_bytes());
            written.extend(stamp.device.0);
            written.extend(u32::try_from(contents.len()).unwrap().to_be_bytes());
            written.extend(contents);
        }
        assert!(written == bytes);
    }

    pub fn file(case: &mut Case) {
        let key = case.vault_key();
        if case.has("file") {
            let file = case.input_bytes("file");
            if case.input.remove("from_storage").is_some() {
                return stored(case, &key.unwrap(), &file);
            }
            let place = case.input.remove("place").map(|place| {
                let id = |name: &str| unhex(place[name].as_str().unwrap());
                let vault = VaultId(id("vault_id").try_into().unwrap());
                (vault, DeviceId(id("device_id").try_into().unwrap()))
            });
            let opened = key.and_then(|key| open_file(&file, &key, place));
            if let Some((_, contents)) = case.result(opened) {
                case.same("contents", &**contents);
            }
            return;
        }

        let key = key.unwrap();
        let slots = any_slots(&case.input_bytes("slots"));
        let header = NewHeader {
            min_reader: case.input_number("min_reader").try_into().unwrap(),
            vault: case.vault(),
            device: case.device(),
            sequence: case.input_number("sequence"),
            slots,
        };
        let salt = case.input_bytes("file_salt");
        let contents = case.input_bytes("contents");
        let random = [&salt[..], &case.input_bytes("nonce")].concat();
        let mut random = Listed(random);
        let sealed = seal_file(&mut random, &header, &key, &contents);
        let Some(file) = case.result(sealed) else {
            // It was refused before it took any.
            random.0.clear();
            return;
        };
        case.same("fingerprint", fingerprint(&file));
        // The largest files are not in their case.
        if case.expect.contains_key("file") {
            case.same("file", &file);
            let info = case.expect_bytes("info");
            case.same("body_key", &derive(&[key.as_bytes()], &salt, &[&info])[..]);
        }

        let place = Some((header.vault, header.device));
        let (read, body) = open_file(&file, &key, place).unwrap();
        assert!(**body == contents);
        let read = NewHeader {
            min_reader: read.min_reader,
            vault: read.vault,
            device: read.device,
            sequence: read.sequence,
            slots: read.slots,
        };
        assert_eq!(read, header);
    }

    /// A file from storage that no round merges. The core gives no error for it, but a
    /// report, and that says only whether another version may be able to read the file.
    fn stored(case: &mut Case, key: &VaultKey, file: &[u8]) {
        let example = unhex(&case.files["format.md 12"]);
        let header = read_header(&example).unwrap();
        let saved = Saved {
            file: example,
            state: SavedState::default(),
        };
        let place = (header.vault, header.device);
        let (env, clock) = (&mut Midnight, ClockReport::default());
        let vault = Vault::unlock(env, &saved, place, Credential::Key(key), clock).unwrap();

        let device = DeviceId([7; 8]);
        let files = [StoredFile {
            device,
            bytes: file,
        }];
        let round = vault.prepare_round(env, &files, None, Answers::default());
        let error = case.expect.remove("error").unwrap();
        let other_version = file.starts_with(b"Y3PV") && error != "Damaged";
        let report = if other_version {
            Report::NotRecognised(device)
        } else {
            Report::Unreadable(device)
        };
        assert_eq!(round.unwrap().reports().collect::<Vec<_>>(), [report]);
    }

    fn storage_value(storage: &Storage) -> Value {
        let (kind, texts, path_style) = match storage {
            Storage::Server {
                address,
                device_code,
            } => (1, vec![address, device_code], None),
            Storage::S3 {
                address,
                region,
                bucket,
                folder,
                key_id,
                secret,
                path_style,
            } => {
                let texts = vec![address, region, bucket, folder, key_id, secret];
                (2, texts, Some(*path_style))
            }
            Storage::GoogleDrive {
                account_id,
                account_name,
                folder_id,
            } => (3, vec![account_id, account_name, folder_id], None),
            Storage::OneDrive {
                account_id,
                account_name,
            } => (4, vec![account_id, account_name], None),
        };
        let texts = texts
            .into_iter()
            .map(|text| Value::Text(String::clone(text)));
        let settings = texts.chain(path_style.map(Value::Bool));
        let settings = (1..).zip(settings).collect();
        Value::Array(vec![Value::Uint(kind), Value::Map(settings)])
    }

    fn pairing_value(pairing: &Pairing) -> Value {
        let bytes = |bytes: &[u8]| Value::Bytes(bytes.to_vec());
        let files = pairing
            .devices
            .iter()
            .map(|(device, sequence, fingerprint)| {
                let parts = [bytes(&device.0), Value::Uint(*sequence), bytes(fingerprint)];
                Value::Array(parts.into())
            });
        Value::Map(vec![
            (1, bytes(&pairing.vault.0)),
            (2, bytes(pairing.secret.as_bytes())),
            (3, storage_value(&pairing.storage)),
            (4, bytes(&pairing.slots)),
            (5, Value::Array(files.collect())),
        ])
    }

    fn update_value((vault, storage): &(VaultId, Storage)) -> Value {
        let vault = Value::Bytes(vault.0.to_vec());
        Value::Map(vec![(1, vault), (3, storage_value(storage))])
    }

    type Written = Result<(String, zeroize::Zeroizing<String>), Error>;

    /// Reads a code or only its contents, or writes one: `write` gets what `read` gave, and the
    /// random bytes. The key is made from the label, and for a storage update from the vault key.
    fn code<T>(
        case: &mut Case,
        (label, vault_key): (&str, &[u8]),
        read: impl Fn(&str, &str) -> Result<T, Error>,
        read_contents: impl Fn(&[u8]) -> Result<T, Error>,
        to_value: impl Fn(&T) -> Value,
        write: impl Fn(&mut Listed, &T) -> Written,
    ) {
        if !case.has("password_random") {
            let read = if case.has("code") {
                read(&case.input_text("code"), &case.input_text("password"))
            } else {
                let cbor = case.input_bytes("cbor");
                if let Some(contents) = case.input.remove("contents") {
                    assert_eq!(**encode(&value(&contents)).unwrap(), cbor);
                }
                read_contents(&cbor)
            };
            if let Some(contents) = case.result(read) {
                assert_eq!(to_value(&contents), value(&case.expect("contents")));
            }
            return;
        }
        // The longest contents are given as CBOR, in parts.
        let contents = if case.has("cbor") {
            decode(&case.input_bytes("cbor")).unwrap()
        } else {
            value(&case.input("contents"))
        };
        let parsed = read_contents(&encode(&contents).unwrap()).unwrap();
        assert_eq!(to_value(&parsed), contents);

        let password = case.input_bytes("password_random");
        let (salt, nonce) = (case.input_bytes("salt"), case.input_array("nonce"));
        let random = &mut Listed([&password[..], &salt, &nonce].concat());
        let Some((code, shown)) = case.result(write(random, &parsed)) else {
            random.0.clear();
            return;
        };
        assert_eq!(to_value(&read(&code, &shown).unwrap()), contents);
        // The longest code is not in its case.
        if !case.expect.contains_key("code") {
            return;
        }
        assert_eq!(case.expect("code"), code);
        assert_eq!(case.expect("password"), *shown);

        // The values on the way.
        let cbor = encode(&contents).unwrap();
        case.same("cbor", &**cbor);
        let key = derive(
            &[&case.expect_bytes("hash"), vault_key],
            &salt,
            &[label.as_bytes()],
        );
        case.same("key", &key[..]);
        let header = case.expect_bytes("header");
        let sealed = seal(&key, &nonce, &header, &cbor).unwrap();
        let bytes = base64url(code.split_once(':').unwrap().1);
        assert_eq!(bytes, [header, sealed].concat());
    }

    /// The bytes of a right code.
    fn base64url(text: &str) -> Vec<u8> {
        use base64ct::{Base64UrlUnpadded, Encoding};
        Base64UrlUnpadded::decode_vec(text).unwrap()
    }

    pub fn pairing(case: &mut Case) {
        let label = ("y3p/1/code/pairing", &[][..]);
        let write = |random: &mut Listed, pairing: &Pairing| write_pairing(random, pairing);
        code(
            case,
            label,
            read_pairing,
            pairing_from_contents,
            pairing_value,
            write,
        );
    }

    pub fn storage_update(case: &mut Case) {
        // The last step, which the core leaves to its caller.
        let unlocked = case.input.remove("unlocked_vault");
        let is_whole = case.has("code") || case.has("password_random");
        let key = is_whole.then(|| case.input("vault_key"));
        let key = key.filter(|key| !key.is_null());
        let key = key.map(|key| VaultKey::from_bytes(&unhex(key.as_str().unwrap())).unwrap());
        let key_bytes = key.as_ref().map_or(&[][..], |key| key.as_bytes());
        let check = |(vault, storage): (VaultId, Storage)| match &unlocked {
            Some(id) if unhex(id.as_str().unwrap()) != vault.0 => Err(Error::WrongPlace),
            _ => Ok((vault, storage)),
        };
        let read = |code: &str, password: &str| {
            read_storage_update(code, password, key.as_ref()).and_then(check)
        };
        let read_contents = |cbor: &[u8]| storage_update_from_contents(cbor).and_then(check);
        let write = |random: &mut Listed, (vault, storage): &(VaultId, Storage)| {
            write_storage_update(random, *vault, key.as_ref().unwrap(), storage)
        };
        code(
            case,
            ("y3p/1/code/storage", key_bytes),
            read,
            read_contents,
            update_value,
            write,
        );
    }

    pub fn local_secret(case: &mut Case) {
        let key = case.vault_key().unwrap();
        let (vault, device) = (case.vault(), case.device());
        let purpose = match &case.input_text("purpose")[..] {
            "storage" => LocalPurpose::Storage,
            "draft" => LocalPurpose::Draft,
            other => panic!("purpose {other}"),
        };
        if case.has("local_secret") {
            let secret = case.input_bytes("local_secret");
            let opened = open_local(&key, vault, device, purpose, &secret);
            assert!(case.result(opened).is_none());
            return;
        }
        let plain = case.input_bytes("plain");
        let random = &mut Listed(case.input_bytes("nonce"));
        let secret = seal_local(random, &key, vault, device, purpose, &plain).unwrap();
        case.same("local_secret", &secret);
        assert_eq!(
            **open_local(&key, vault, device, purpose, &secret).unwrap(),
            plain
        );
        let info = case.expect_bytes("info");
        case.same("key", &derive(&[key.as_bytes()], &[], &[&info])[..]);
    }

    /// The unit test of the core writes the example: that needs an open vault.
    pub fn passkey(case: &mut Case) {
        let secret: [u8; 32] = case.input_bytes("secret").try_into().unwrap();
        if case.has("sealed_lock_key") {
            let sealed = case.input_bytes("sealed_lock_key");
            let opened = y3p_core::test_tools::open_lock_of_vector(case.vault(), &secret, &sealed);
            assert!(case.result(opened).is_none());
            return;
        }
        if case.has("lock_key") {
            let (key, nonce) = (case.input_bytes("lock_key"), case.input_array("nonce"));
            let sealed = case.expect_bytes("sealed_lock_key");
            assert!(
                y3p_core::test_tools::open_lock_of_vector(case.vault(), &secret, &sealed).is_ok()
            );
            let info = case.expect_bytes("info");
            let of_passkey = derive(&[&secret], &[], &[&info]);
            case.same("key", &of_passkey[..]);
            let again = seal(&of_passkey, &nonce, &info, &key).unwrap();
            assert_eq!(sealed, [&nonce[..], &again].concat());
            return;
        }
        if case.has("sealed_key") {
            let sealed = case.input_bytes("sealed_key");
            let opened = open_with_passkey(case.vault(), &secret, &sealed);
            assert!(case.result(opened).is_none());
            return;
        }
        let nonce = case.input_bytes("nonce");
        let key = case.vault_key().unwrap();
        let sealed = case.expect_bytes("sealed_key");
        assert_eq!(sealed[..24], nonce);
        let opened = open_with_passkey(case.vault(), &secret, &sealed).unwrap();
        assert_eq!(opened.as_bytes(), key.as_bytes());
        let info = case.expect_bytes("info");
        case.same("key", &derive(&[&secret], &[], &[&info])[..]);
    }

    pub fn body(case: &mut Case) {
        let min_reader = case.input_number("min_reader").try_into().unwrap();
        let device = case.device();
        let cbor = case.input_bytes("cbor");
        if let Some(json) = case.input.remove("value") {
            assert!(**encode(&value(&json)).unwrap() == cbor);
        }
        let read = decode_body(&cbor, min_reader, device);
        let Some((shared, notes)) = case.result(read) else {
            return;
        };
        let expect = case.expect("value");
        if case.has("slots") {
            let slots = Slots::from_bytes(&case.input_bytes("slots")).unwrap();
            case.same("content_digest", content_digest(&shared, &slots).unwrap());
        }
        let written = encode_body(&shared, &notes, device).unwrap();
        assert!(
            *written == *encode(&value(&expect)).unwrap(),
            "another value"
        );
        assert!(min_reader > 1 || **written == cbor);
    }

    pub fn fields(case: &mut Case) {
        let field = |json: Json| Field::from_value(value(&json)).unwrap();
        if case.has("list") {
            let (list, other) = (
                read_list(&case.input("list")),
                read_list(&case.input("other")),
            );
            assert_eq!(case.expect("covers"), list.includes(&other));
            let joined = read_list(&case.expect("joined"));
            assert_eq!(list.join(&other), joined);
            assert_eq!(other.join(&list), joined);
        } else if case.has("history") {
            let Field::History(history) = field(case.input("history")) else {
                panic!("not a history");
            };
            let current = case.expect("current");
            let current = (!current.is_null()).then(|| read_stamp(&current));
            assert_eq!(history.current().map(|(stamp, _)| *stamp), current);
            assert_eq!(case.expect("conflict"), history.conflict());
            // All versions that are not replaced ones.
            let replaced = case.expect("replaced");
            let replaced: Vec<_> = replaced
                .as_array()
                .unwrap()
                .iter()
                .map(read_stamp)
                .collect();
            let unreplaced = history.unreplaced();
            for stamp in &replaced {
                assert!(!unreplaced.iter().any(|(at, _)| *at == stamp), "{stamp:?}");
            }
            let versions = Field::History(history.clone())
                .to_value()
                .into_array()
                .unwrap();
            let Value::Array(versions) = &versions[2] else {
                panic!("no versions");
            };
            assert_eq!(versions.len(), replaced.len() + unreplaced.len());
        } else {
            let (a, b) = (field(case.input("a")), field(case.input("b")));
            let joined = value(&case.expect("joined"));
            assert_eq!(a.join(&b).to_value(), joined);
            assert_eq!(b.join(&a).to_value(), joined);
            assert_eq!(a.join(&b).join(&b).to_value(), joined);
        }
    }

    pub fn merge(case: &mut Case) {
        if case.has("a_slots") {
            let read = |bytes: Vec<u8>| Slots::from_bytes(&bytes).unwrap();
            let (a, b) = (case.input_bytes("a_slots"), case.input_bytes("b_slots"));
            let (a, b) = (read(a), read(b));
            let merged = any_slots(&case.expect_bytes("merged_slots"));
            assert_eq!(a.merge(&b), merged);
            assert_eq!(b.merge(&a), merged);
            assert_eq!(merged.merge(&a).merge(&b), merged);
            return;
        }
        let (a, b) = (read_shared(&case.input("a")), read_shared(&case.input("b")));
        let merged = read_shared(&case.expect("merged"));
        assert_eq!(a.merge(&b), merged);
        assert_eq!(b.merge(&a), merged);
        for again in [&a, &b, &merged] {
            assert_eq!(merged.merge(again), merged, "merged again");
        }
    }

    pub fn erase(case: &mut Case) {
        if !case.has("files") {
            return merge(case);
        }
        let files = case.input("files");
        let mut files = files.as_array().unwrap().iter().map(read_shared);
        let first = files.next().unwrap();
        let merged = files.fold(first, |merged, file| merged.merge(&file));
        assert_eq!(merged, read_shared(&case.expect("merged")));
    }

    pub fn split(case: &mut Case) {
        let mut shared = read_shared(&case.input("shared"));
        let old = DeviceId(case.input_array("old"));
        let new = DeviceId(case.input_array("new"));
        shared.reidentify(old, new, case.input_number("common"));
        assert_eq!(shared, read_shared(&case.expect("shared")));
    }
}
