//! Random vaults through two implementations: the core, and `tools/second-reader`, which was
//! written from the spec alone. Its README describes the command and both JSON forms.
//!
//! Both open the same two files, merge them and write a new one, and every byte must be the
//! same. Then both do that again with the files that the other implementation wrote.
//! At the end, both do every step of random devices: see `cross/devices.rs`.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::integer_division,
    clippy::panic,
    clippy::string_slice,
    clippy::unwrap_used
)]

#[path = "../../y3p-core/tests/bodies/mod.rs"]
mod bodies;
#[path = "cross/devices.rs"]
mod devices;
#[path = "../src/notation.rs"]
mod notation;
#[path = "../src/run.rs"]
mod run;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use proptest::collection::btree_map;
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngSeed, TestRunner};
use serde_json::{Value as Json, json};
use y3p_core::Error::{
    Damaged, InvalidContents, InvalidValue, NeedsNewerVersion, ReadOnly, TooLarge, UnknownFormat,
    WrongCredential, WrongPlace,
};
use y3p_core::cbor::{Value, decode, encode};
use y3p_core::crypto::{HashSetting, MasterPassword, SecretKey, VaultKey};
use y3p_core::test_tools::example_lock;
use y3p_core::{
    DeviceId, Env, Error, Field, Header, KeysToWrap, NewHeader, Notes, Shared, Slots, Stamp,
    VaultId, decode_body, encode_body, open_file, read_header, seal_file, unwrap_password,
};

use crate::bodies::{Pairs, body, encoded, map, notes, stamp};
use crate::devices::{World, differing, input_of};

/// How many random cases there are. Every tenth is refused.
const CASES: usize = 200;

/// Which random cases. Any other number gives others.
const SEED: u64 = 15;

/// No random contents name these.
const DEVICE_A: [u8; 8] = [0x80; 8];
const DEVICE_B: [u8; 8] = [0x81; 8];
const DEVICE_C: [u8; 8] = [0x82; 8];

/// A file, before it is sealed.
#[derive(Clone, Debug)]
struct Source {
    vault: [u8; 16],
    key: [u8; 32],
    device: [u8; 8],
    sequence: u64,
    min_reader: u16,
    salt: [u8; 32],
    nonce: [u8; 24],
    slots: Vec<u8>,
    contents: Vec<u8>,
}

impl Source {
    fn file(&self) -> Vec<u8> {
        let header = NewHeader {
            min_reader: self.min_reader,
            vault: VaultId(self.vault),
            device: DeviceId(self.device),
            sequence: self.sequence,
            slots: Slots::from_bytes(&self.slots).unwrap(),
        };
        let random = &mut Listed([&self.salt[..], &self.nonce].concat());
        let key = VaultKey::from_bytes(&self.key).unwrap();
        seal_file(random, &header, &key, &self.contents).unwrap()
    }

    fn change_body(&mut self, change: impl Fn(&mut Pairs)) {
        let pairs = decode(&self.contents).unwrap().into_map().unwrap();
        let mut pairs = pairs.into_iter().collect();
        change(&mut pairs);
        self.contents = encoded(&pairs);
    }
}

/// Gives these random bytes.
struct Listed(Vec<u8>);

impl Env for Listed {
    fn now_ms(&self) -> u64 {
        0
    }

    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
        let rest = self.0.split_off(out.len());
        out.clone_from_slice(&self.0);
        self.0 = rest;
        Ok(())
    }
}

#[derive(Clone, Debug)]
enum Key {
    Vault(Vec<u8>),
    Password(&'static str, [u8; 16]),
}

/// One case of the command.
#[derive(Clone, Debug)]
struct Case {
    name: String,
    a: Vec<u8>,
    b: Vec<u8>,
    key: Key,
    device: [u8; 8],
    sequence: u64,
    salt: [u8; 32],
    nonce: [u8; 24],
    /// Without them, the new file has those of `a`.
    notes: Option<Vec<u8>>,
}

impl Case {
    fn json(&self) -> Json {
        let key = match &self.key {
            Key::Vault(key) => json!({ "vault_key": hex(key) }),
            Key::Password(password, secret) => {
                json!({ "password": password, "secret_key": hex(secret) })
            }
        };
        let mut json = json!({
            "name": self.name,
            "a": hex(&self.a),
            "b": hex(&self.b),
            "key": key,
            "device_id": hex(&self.device),
            "sequence": self.sequence.to_string(),
            "file_salt": hex(&self.salt),
            "nonce": hex(&self.nonce),
        });
        if let Some(notes) = &self.notes {
            json["notes"] = hex(notes).into();
        }
        json
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(digits: &Json) -> Vec<u8> {
    let digits = digits.as_str().unwrap().as_bytes();
    let byte = |pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap();
    digits.chunks(2).map(byte).collect()
}

/// The new file, and the CBOR of its contents.
#[derive(PartialEq)]
struct Merged {
    file: Vec<u8>,
    contents: Vec<u8>,
}

/// "Opening one file" in section 6 of format.md, up to its contents.
fn open(
    file: &[u8],
    key: &Key,
    vault: Option<VaultId>,
) -> Result<(Header, VaultKey, Vec<u8>), Error> {
    let password = match key {
        Key::Vault(_) => None,
        Key::Password(password, secret) => Some((
            MasterPassword::new(password)?,
            SecretKey::from_bytes(secret)?,
        )),
    };
    let held = match key {
        Key::Vault(key) => Some(VaultKey::from_bytes(key)?),
        Key::Password(..) => None,
    };
    let header = read_header(file)?;
    if vault.is_some_and(|vault| vault != header.vault) {
        return Err(WrongPlace);
    }
    let key = match (held, password) {
        (Some(key), _) => key,
        (None, Some((password, secret))) => {
            let slot = header.slots.password().ok_or(Damaged)?;
            unwrap_password(header.vault, slot, &password, &secret)?
        }
        (None, None) => return Err(InvalidValue),
    };
    let (header, contents) = open_file(file, &key, None)?;
    Ok((header, key, contents.to_vec()))
}

/// What the README of the second reader says, done by the core.
fn merge(case: &Case) -> Result<Merged, Error> {
    let (a, key, contents) = open(&case.a, &case.key, None)?;
    let (shared, notes) = decode_body(&contents, a.min_reader, a.device)?;
    if a.min_reader > 1 {
        return Err(ReadOnly);
    }
    let (b, other_key, contents) = open(&case.b, &case.key, Some(a.vault))?;
    if other_key.as_bytes() != key.as_bytes() {
        return Err(Damaged);
    }
    if b.min_reader > 1 {
        return Err(NeedsNewerVersion);
    }
    let (other, _) = decode_body(&contents, b.min_reader, b.device)?;

    let merged = shared.merge(&other);
    let device = DeviceId(case.device);
    let contents = match &case.notes {
        None => encode_body(&merged, &notes, device)?.to_vec(),
        Some(notes) => with_notes(&merged, notes)?,
    };
    let header = NewHeader {
        min_reader: 1,
        vault: a.vault,
        device,
        sequence: case.sequence,
        slots: a.slots.merge(&b.slots),
    };
    let random = &mut Listed([&case.salt[..], &case.nonce].concat());
    let file = seal_file(random, &header, &key, &contents)?;

    let (_, written) = open_file(&file, &key, Some((a.vault, device)))?;
    let (shared, notes) = decode_body(&written, 1, device)?;
    // The core writes what it reads.
    if **encode_body(&shared, &notes, device)? != contents {
        return Err(InvalidContents);
    }
    Ok(Merged {
        file,
        contents: contents.to_vec(),
    })
}

/// A body with notes as they are in the input, right or not.
fn with_notes(shared: &Shared, notes: &[u8]) -> Result<Vec<u8>, Error> {
    let body = encode_body(shared, &Notes::default(), DeviceId(DEVICE_C))?;
    let pairs = decode(&body)?.into_map().ok_or(InvalidContents)?;
    let mut pairs: Pairs = pairs.into_iter().collect();
    pairs.insert(5, decode(notes)?);
    Ok(encode(&map(pairs))?.to_vec())
}

/// Runs the command. `name` is for its two files, which stay in `target/tmp`.
fn command(name: &str, input: &Json) -> Json {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let [input_file, output] =
        ["in", "out"].map(|end| folder.join(format!("cross-{name}-{end}.json")));
    fs::write(&input_file, input.to_string()).unwrap();

    let command = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tools/second-reader/src/cross.ts"
    );
    let run = Command::new("node")
        .args([command.as_ref(), &*input_file, &*output])
        .output();
    let run = match run {
        Ok(run) => run,
        Err(error) => panic!("This test needs Node 26, and `node` did not start: {error}"),
    };
    assert!(
        run.status.success(),
        "{command} failed. It needs Node 26, and the packages that `pnpm install` gets.\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    serde_json::from_slice(&fs::read(&output).unwrap()).unwrap()
}

fn second_reader(name: &str, cases: &[Case]) -> Vec<Result<Merged, String>> {
    let all: Vec<_> = cases.iter().map(Case::json).collect();
    let results = command(name, &json!({ "cases": all }));
    let results = results["cases"].as_array().unwrap();
    assert_eq!(results.len(), cases.len());
    let result = |(case, json): (&Case, &Json)| {
        assert_eq!(json["name"], case.name);
        match json.get("error") {
            Some(error) => Err(error.as_str().unwrap().to_owned()),
            None => Ok(Merged {
                file: unhex(&json["file"]),
                contents: unhex(&json["contents"]),
            }),
        }
    };
    cases.iter().zip(results).map(result).collect()
}

/// Both implementations do all cases, and must agree. Gives what they wrote.
fn cross(name: &str, cases: &[Case]) -> Vec<Result<Merged, Error>> {
    let core: Vec<_> = cases.iter().map(merge).collect();
    let second = second_reader(name, cases);
    let mut wrong = vec![];
    for (case, (core, second)) in cases.iter().zip(core.iter().zip(&second)) {
        let what = match (core, second) {
            (Ok(core), Ok(second)) if core == second => continue,
            (Err(core), Err(second)) if format!("{core:?}") == *second => continue,
            (Ok(core), Ok(second)) if core.contents != second.contents => format!(
                "other contents:\n  core   {}\n  second {}",
                hex(&core.contents),
                hex(&second.contents)
            ),
            (Ok(_), Ok(_)) => "the same contents, but another file".to_owned(),
            (core, second) => {
                let [core, second] = [
                    core.as_ref().err().map(|error| format!("{error:?}")),
                    second.as_ref().err().cloned(),
                ]
                .map(|error| error.unwrap_or_else(|| "a file".to_owned()));
                format!("the core gives {core}, the second reader {second}")
            }
        };
        wrong.push(format!("{}: {what}", case.name));
    }
    assert!(
        wrong.is_empty(),
        "The implementations differ. The spec decides which one is wrong. The input is in \
         target/tmp/cross-{name}-in.json.\n{}",
        wrong.join("\n")
    );
    core
}

fn random<S: Strategy>(runner: &mut TestRunner, strategy: &S) -> S::Value {
    strategy.new_tree(runner).unwrap().current()
}

/// Slots with keys that are not real, and often with equal stamps.
fn slots() -> impl Strategy<Value = Vec<u8>> {
    let filled = |lengths: &'static [usize]| {
        (0..3_u8, prop::sample::select(lengths)).prop_map(|(byte, length)| vec![byte; length])
    };
    let password =
        (1..=2_u8, filled(&[184])).prop_map(|(setting, rest)| [vec![setting], rest].concat());
    let place = (prop::sample::select(&[0_u8, 3, 255][..]), 0..2_u8);
    let unknown = btree_map(place, (stamp(), filled(&[0, 1, 2, 40])), 0..4);
    let known = ((stamp(), password), (stamp(), filled(&[0, 168])));
    (known, unknown).prop_map(|((password, recovery), mut all)| {
        all.extend([((1, 0), password), ((2, 0), recovery)]);
        let mut bytes = vec![];
        for ((kind, id), ((tick, device), contents)) in all {
            let length = u32::try_from(contents.len()).unwrap().to_be_bytes();
            let head = [
                &[kind][..],
                &[id; 16],
                &tick.to_be_bytes(),
                &device,
                &length,
            ];
            bytes.extend([&head.concat()[..], &contents].concat());
        }
        bytes
    })
}

/// A random file of a vault. The tests set its vault id and key.
fn source(device: [u8; 8]) -> impl Strategy<Value = Source> {
    let random = (any::<[u8; 32]>(), any::<[u8; 24]>());
    (slots(), body(), 1..=u64::MAX, random).prop_map(
        move |(slots, body, sequence, (salt, nonce))| Source {
            vault: [0; 16],
            key: [0; 32],
            device,
            sequence,
            min_reader: 1,
            salt,
            nonce,
            slots,
            contents: encoded(&body),
        },
    )
}

/// What a new file needs: its device, sequence, salt, nonce and notes.
type New = ([u8; 8], u64, [u8; 32], [u8; 24], Option<Vec<u8>>);

fn new_file() -> impl Strategy<Value = New> {
    let device = prop::sample::select(vec![DEVICE_A, DEVICE_B, DEVICE_C]);
    let notes = notes().prop_map(|notes| encode(&notes).unwrap().to_vec());
    let notes = prop::option::of(notes);
    (
        device,
        1..=u64::MAX,
        any::<[u8; 32]>(),
        any::<[u8; 24]>(),
        notes,
    )
}

fn case(name: String, a: Vec<u8>, b: Vec<u8>, key: Key, new: New) -> Case {
    let (device, sequence, salt, nonce, notes) = new;
    Case {
        name,
        a,
        b,
        key,
        device,
        sequence,
        salt,
        nonce,
        notes,
    }
}

fn runner() -> TestRunner {
    TestRunner::new(Config {
        rng_seed: RngSeed::Fixed(SEED),
        failure_persistence: None,
        ..Config::default()
    })
}

/// How a case is made wrong.
enum Change {
    /// In the files, before they are sealed.
    Files(fn(&mut Source, &mut Source)),
    /// In the bytes of the case.
    Case(fn(&mut Case)),
}

/// One for every tenth case.
const REFUSED: [(&str, Error, Change); CASES / 10] = {
    use Change::{Case, Files};
    [
        (
            "a: last byte of the tag",
            Damaged,
            Case(|case| *case.a.last_mut().unwrap() ^= 1),
        ),
        ("b: file salt", Damaged, Case(|case| case.b[41] ^= 1)),
        ("a: cut short", Damaged, Case(|case| case.a.truncate(1000))),
        ("b: empty", Damaged, Case(|case| case.b.clear())),
        (
            "a: another magic",
            UnknownFormat,
            Case(|case| case.a[3] = b'C'),
        ),
        (
            "b: a trial version",
            UnknownFormat,
            Case(|case| case.b[4..6].clone_from_slice(&[0xff, 1])),
        ),
        (
            "a: object type 2",
            NeedsNewerVersion,
            Case(|case| case.a[6] = 2),
        ),
        (
            "b: too many slots",
            TooLarge,
            Case(|case| case.b[98] = 0xff),
        ),
        (
            "b: sequence 0",
            Damaged,
            Case(|case| case.b[31..39].fill(0)),
        ),
        (
            "another vault key",
            Damaged,
            Case(|case| case.key = Key::Vault(vec![0xff; 32])),
        ),
        (
            "vault key of 31 bytes",
            InvalidValue,
            Case(|case| case.key = Key::Vault(vec![1; 31])),
        ),
        (
            "notes with the new device in them",
            InvalidContents,
            Case(|case| {
                let id = Value::Bytes(case.device.to_vec());
                let short = Value::Bytes(vec![0; 8]);
                let empty = Value::Array(vec![]);
                let known = vec![id, Value::Uint(1), short, Value::Uint(0), empty];
                let notes = Value::Map(vec![
                    (1, Value::Array(vec![])),
                    (2, Value::Array(vec![Value::Array(known)])),
                    (3, Value::Uint(0)),
                    (4, Value::Uint(0)),
                ]);
                case.notes = Some(encode(&notes).unwrap().to_vec());
            }),
        ),
        (
            "notes without keys",
            InvalidContents,
            Case(|case| case.notes = Some(vec![0xa0])),
        ),
        (
            "b: another vault",
            WrongPlace,
            Files(|_, b| b.vault = [0xff; 16]),
        ),
        ("a: newer", ReadOnly, Files(|a, _| a.min_reader = 2)),
        (
            "a: newer, without contents",
            InvalidContents,
            Files(|a, _| {
                a.min_reader = 2;
                a.contents = vec![0xa0];
            }),
        ),
        (
            "b: newer, without contents",
            NeedsNewerVersion,
            Files(|_, b| {
                b.min_reader = 2;
                b.contents = vec![0xa0];
            }),
        ),
        (
            "b: unknown key 6",
            NeedsNewerVersion,
            Files(|_, b| {
                b.change_body(|body| {
                    body.insert(6, Value::Null);
                })
            }),
        ),
        (
            "a: settings are not a map",
            InvalidContents,
            Files(|a, _| {
                a.change_body(|body| {
                    body.insert(1, Value::Array(vec![]));
                })
            }),
        ),
        (
            "b: a byte after the contents",
            Damaged,
            Files(|_, b| b.contents.push(0)),
        ),
    ]
};

fn count(counts: &mut BTreeMap<&'static str, usize>, what: &'static str, found: bool) {
    *counts.entry(what).or_default() += usize::from(found);
}

/// Counts what happened in a merge, so that the test shows that it tried everything.
fn look(counts: &mut BTreeMap<&'static str, usize>, files: &[Source; 2], merged: &Merged) {
    let read = |contents: &[u8], device| decode_body(contents, 1, DeviceId(device)).unwrap().0;
    let [a, b] = files
        .each_ref()
        .map(|file| read(&file.contents, file.device));
    let merged = read(&merged.contents, [0x90; 8]);
    let mut had = a.entries.keys().chain(b.entries.keys());
    let entries = || merged.entries.values();
    let fields = || entries().flat_map(|entry| &entry.fields);
    let mut add = |what, found| count(counts, what, found);

    add("erased", had.any(|id| !merged.entries.contains_key(id)));
    let is_back = |id| merged.erased.contains_key(id);
    add("erased and still there", merged.entries.keys().any(is_back));
    add("in the trash", entries().any(|entry| entry.in_trash()));
    add(
        "back from the trash",
        entries().any(|entry| entry.trash.is_some() && !entry.in_trash()),
    );
    add(
        "unknown type",
        entries().any(|entry| !(1..=3).contains(&entry.kind)),
    );
    let is_conflict =
        |field: &Field| matches!(field, Field::History(history) if history.conflict());
    add("conflict", fields().any(|(_, field)| is_conflict(field)));
    add(
        "unknown field",
        fields().any(|(number, _)| !(1..=10).contains(number)),
    );
    let secrets = || {
        let later = fields().filter(|(number, _)| (18..=255).contains(*number));
        later.filter_map(|(_, field)| match field {
            Field::History(history) => Some(history.unreplaced()),
            _ => None,
        })
    };
    let has = |is_sealed: bool| {
        let mut versions = secrets().flatten();
        versions.any(|(_, version)| matches!(version.value, Value::Bytes(_)) == is_sealed)
    };
    add("sealed unknown secret", has(true));
    add("plain unknown secret", has(false));
    add("settings field 2", merged.settings.contains_key(&2));
    let is_filled = |(_, records): (_, &BTreeMap<_, _>)| !records.is_empty();
    add("unknown collection", merged.unknown.iter().any(is_filled));
    let is_removed = |record: &BTreeMap<u64, Field>| record.contains_key(&4);
    add("removed device", merged.devices.values().any(is_removed));
    for (number, name) in (1..).zip([
        "name",
        "account",
        "icon",
        "icon hue",
        "notes",
        "one-time code",
        "password",
        "token",
        "token expiry",
        "websites",
    ]) {
        add(name, fields().any(|(field, _)| *field == number));
    }
    add("passkey", fields().any(|(field, _)| *field == 17));
}

#[test]
fn both_implementations_merge_random_vaults_to_the_same_bytes() {
    let runner = &mut runner();
    let (pair, new_file) = ((source(DEVICE_A), source(DEVICE_B)), new_file());
    let mut all = vec![];
    let mut cases = vec![];
    for at in 0..CASES {
        let (mut a, mut b) = random(runner, &pair);
        // Ten cases for each vault, so that their files can be merged with each other.
        let vault = u8::try_from(at / 10).unwrap();
        for file in [&mut a, &mut b] {
            file.vault = [vault; 16];
            file.key = [vault; 32];
        }
        let refused = at.is_multiple_of(10).then(|| &REFUSED[at / 10]);
        let name = refused.map_or("random", |(name, ..)| name);
        if let Some((.., Change::Files(change))) = refused {
            change(&mut a, &mut b);
        }
        let key = Key::Vault(vec![vault; 32]);
        let new = random(runner, &new_file);
        let mut case = case(format!("{at}: {name}"), a.file(), b.file(), key, new);
        if let Some((.., Change::Case(change))) = refused {
            change(&mut case);
        }
        all.push([a, b]);
        cases.push(case);
    }

    let results = cross("random", &cases);
    let mut counts = BTreeMap::new();
    for (at, result) in results.iter().enumerate() {
        match (result, at.is_multiple_of(10)) {
            (Ok(merged), false) => look(&mut counts, &all[at], merged),
            (result, true) => assert_eq!(
                result.as_ref().err(),
                Some(&REFUSED[at / 10].1),
                "{}",
                cases[at].name
            ),
            (Err(error), false) => panic!("{}: {error:?}", cases[at].name),
        }
    }
    println!("{counts:?}");
    let rare: Vec<_> = counts.iter().filter(|(_, count)| **count < 10).collect();
    assert!(rare.is_empty(), "less than 10 cases have these: {rare:?}");

    // The files that came out, two of a vault each. Both sides wrote the same bytes, so these
    // are the files of the second reader too.
    let mut again = vec![];
    for (at, pair) in results.chunks(2).enumerate() {
        if let [Ok(a), Ok(b)] = pair {
            let new = random(runner, &new_file);
            let key = cases[2 * at].key.clone();
            again.push(case(
                format!("again {at}"),
                a.file.clone(),
                b.file.clone(),
                key,
                new,
            ));
        }
    }
    assert_eq!(again.len(), CASES / 2 - REFUSED.len());
    let again = cross("again", &again);
    assert!(again.iter().all(Result::is_ok));
}

/// With a master password and secret key, which takes a second of Argon2id for each file.
#[test]
fn both_implementations_open_vaults_with_a_password() {
    let runner = &mut runner();
    let keys = |file: &Source| {
        let vault = VaultId(file.vault);
        let key = VaultKey::from_bytes(&file.key).unwrap();
        let secret = SecretKey::of(vault, &key);
        (vault, key, secret)
    };
    let slots = |file: &Source, tick: u64, password: &str, setting: HashSetting| {
        let mut slots = Slots::default();
        let stamp = Stamp {
            tick,
            device: DeviceId(file.device),
        };
        let random =
            &mut Listed([[1; 16].to_vec(), file.salt.to_vec(), file.nonce.to_vec()].concat());
        let password = MasterPassword::new(password).unwrap();
        let (vault, key, secret) = keys(file);
        let lock = example_lock();
        let keys = KeysToWrap {
            vault: &key,
            lock: &lock,
        };
        slots
            .set_password(random, vault, stamp, &password, &secret, keys, setting)
            .unwrap();
        slots
            .set_recovery(random, vault, stamp, None, keys)
            .unwrap();
        slots.to_bytes()
    };
    let (standard, low) = (HashSetting::Standard, HashSetting::LowMemory);
    let mut cases = vec![];
    for (name, password, in_b, setting) in [
        ("one password", "horse-battery", "horse-battery", standard),
        (
            "NFKC, and a newer slot with setting 2",
            "\u{fb03}e\u{301}\u{ff11}",
            "ffi\u{e9}1",
            low,
        ),
        (
            "another password in b",
            "horse-battery",
            "horse-batterz",
            standard,
        ),
    ] {
        let (mut a, mut b) = random(runner, &(source(DEVICE_A), source(DEVICE_B)));
        a.slots = slots(&a, 5, password, standard);
        b.slots = slots(&b, 6, in_b, setting);
        let (.., secret) = keys(&a);
        let key = Key::Password(password, *secret.as_bytes());
        let new = random(runner, &new_file());
        cases.push(case(name.to_owned(), a.file(), b.file(), key, new));
    }
    let results = cross("password", &cases);
    let errors: Vec<_> = results.iter().map(|result| result.as_ref().err()).collect();
    assert_eq!(errors, [None, None, Some(&WrongCredential)]);
}

/// How many steps the devices of each random world do.
const STEPS: usize = 250;

/// Whole rounds, and everything between them: see `cross/devices.rs`. For other devices than
/// always, set `Y3P_CROSS` to a number.
fn devices_do_the_same(seed: u64) {
    let more = std::env::var("Y3P_CROSS").map_or(0, |more| more.parse().unwrap());
    let seed = more * 4 + seed;
    let mut world = World::new(seed, runner());
    world.act_until(STEPS);
    println!("{:#?}", world.counts);
    let results = command(&format!("devices-{seed}"), &input_of(&world.steps));
    let results = results["steps"].as_array().unwrap();
    assert_eq!(results.len(), world.steps.len());
    for (at, (step, second)) in world.steps.iter().zip(results).enumerate() {
        let differs = differing(&step.result, second);
        let short = |json: &Json| {
            let text = json.to_string();
            text.chars().take(3000).collect::<String>()
        };
        assert!(
            differs.is_empty(),
            "Step {at} of seed {seed}, {}, gives another {differs:?}. The spec decides who is \
             wrong. The input is in target/tmp/cross-devices-{seed}-in.json.\n  core   {}\n  \
             second {}",
            step.area,
            short(&step.result),
            short(second)
        );
    }
}

macro_rules! worlds {
    ($($name:ident: $seed:literal,)*) => {
        $(
            #[test]
            fn $name() {
                devices_do_the_same($seed);
            }
        )*
    };
}

worlds! {
    random_devices_1: 1,
    random_devices_2: 2,
    random_devices_3: 3,
    random_devices_4: 4,
}
