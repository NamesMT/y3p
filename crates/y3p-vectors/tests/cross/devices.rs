//! Random devices with one vault. Every step is a case of vectors/README.md, which the core
//! does at once, and the second reader afterwards. `saved` in its result is what the device
//! goes on with, so both must also seal the same bytes.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use serde_json::{Value as Json, json};
use y3p_core::cbor::{Value, decode, encode};
use y3p_core::crypto::{VaultKey, derive, open, seal};
use y3p_core::{
    DeviceId, Entry, EntryId, Field, Notes, Shared, Stamp, decode_body, encode_body, fingerprint,
    next_tick, open_file,
};

use crate::bodies::{body, encoded};
use crate::notation::unhex;
use crate::run::{VAULT, run};
use crate::{Source, hex};

const MINUTE: u64 = 60_000;
const DAY: u64 = 24 * 60 * MINUTE;
/// 2027-01-01.
const START: u64 = 1_798_761_600_000;

/// Random numbers that are the same for the same seed (SplitMix64).
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, count: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(count).unwrap()).unwrap()
    }

    fn percent(&mut self, chance: u64) -> bool {
        self.next() % 100 < chance
    }

    fn pick<T: Clone>(&mut self, from: &[T]) -> Option<T> {
        (!from.is_empty()).then(|| from[self.below(from.len())].clone())
    }

    fn hex(&mut self, length: usize) -> String {
        let mut bytes: Vec<u8> = vec![];
        while bytes.len() < length {
            bytes.extend(self.next().to_be_bytes());
        }
        hex(&bytes[..length])
    }
}

fn key() -> Vec<u8> {
    (0x20..0x40).collect()
}

fn lock_key() -> Vec<u8> {
    (0x40..0x60).collect()
}

/// A value of an unknown secret, sealed as in section 3 of lock.md.
fn sealed(id: &EntryId, field: u8, nonce: &[u8], value: &Value) -> Value {
    let key = derive(&[&lock_key()], &[], &[b"y3p/1/lock", &VAULT.0, &id.0]);
    let encoded = encode(value).unwrap();
    let length = u32::try_from(encoded.len()).unwrap().to_be_bytes();
    let mut plain = [&length[..], &encoded].concat();
    plain.resize(plain.len().next_multiple_of(64), 0);
    let sealed = seal(&key, nonce.try_into().unwrap(), &[field], &plain).unwrap();
    Value::Bytes([nonce, &sealed].concat())
}

/// What is in a secret, also in a sealed one.
fn opened(id: &EntryId, field: u8, value: &Value) -> Value {
    let Value::Bytes(sealed) = value else {
        return value.clone();
    };
    let key = derive(&[&lock_key()], &[], &[b"y3p/1/lock", &VAULT.0, &id.0]);
    let (nonce, sealed) = sealed.split_first_chunk().unwrap();
    let plain = open(&key, nonce, &[field], sealed).unwrap();
    let (length, plain) = plain.split_first_chunk().unwrap();
    let length = usize::try_from(u32::from_be_bytes(*length)).unwrap();
    decode(&plain[..length]).unwrap()
}

/// The credential id of the passkey that an entry has now, if what is readable of it is there too.
fn credential_id(id: &EntryId, entry: &Entry) -> Option<Vec<u8>> {
    let (Some(Field::History(history)), Some(Field::Single(_, Value::Array(info)))) =
        (entry.fields.get(&17), entry.fields.get(&257))
    else {
        return None;
    };
    let (_, version) = history.current()?;
    let secret = opened(id, 17, &version.value);
    let Value::Array(secret) = &secret else {
        return None;
    };
    match &secret[..] {
        [_, Value::Bytes(credential_id), ..] if secret[..4] == info[..4] => {
            Some(credential_id.clone())
        }
        _ => None,
    }
}

/// Shared contents of a file of the vault.
fn look(file: &str) -> Shared {
    look_inside(file).0
}

fn look_inside(file: &str) -> (Shared, Notes) {
    let key = VaultKey::from_bytes(&key()).unwrap();
    let (header, contents) = open_file(&unhex(file), &key, None).unwrap();
    decode_body(&contents, 1, header.device).unwrap()
}

struct Device {
    /// `input.vault` of the next step.
    saved: Json,
    /// How far its clock is ahead.
    ahead_ms: u64,
    knows_storage_time: bool,
}

/// One step, for both implementations.
pub struct Step {
    pub area: &'static str,
    pub input: Json,
    pub result: Json,
}

pub struct World {
    random: Random,
    runner: TestRunner,
    now_ms: u64,
    devices: Vec<Device>,
    storage: BTreeMap<String, String>,
    /// What the device with a later version wrote last.
    later: Option<Shared>,
    /// Every file that was once saved or exported, with the id of its device.
    old: Vec<(String, String)>,
    /// The entries that were made with a passkey, and its credential id.
    passkeys: BTreeMap<EntryId, Vec<u8>>,
    pub steps: Vec<Step>,
    /// How often each thing happened.
    pub counts: BTreeMap<String, usize>,
}

fn text(json: &Json) -> &str {
    json.as_str().unwrap()
}

impl World {
    pub fn new(seed: u64, runner: TestRunner) -> Self {
        let mut world = Self {
            random: Random(seed),
            runner,
            now_ms: START,
            devices: vec![],
            storage: BTreeMap::new(),
            later: None,
            old: vec![],
            passkeys: BTreeMap::new(),
            steps: vec![],
            counts: BTreeMap::new(),
        };
        let shared = json!({ "1": {}, "2": [], "3": [], "4": [] });
        let notes = json!({ "1": [], "2": [], "3": "0", "4": "0" });
        let first = json!({
            "device_id": world.random.hex(8), "sequence": "1", "salt": "01",
            "shared": shared, "notes": notes,
        });
        let name = json!({ "rename_device": "First" });
        let result = world.run("edit", json!({ "vault": first, "do": name }), 0);
        world.add(result["saved"].clone());
        world.act_until(1);
        world
    }

    fn count(&mut self, what: impl Into<String>) {
        *self.counts.entry(what.into()).or_default() += 1;
    }

    /// Does a step with the core, and keeps it for the second reader.
    fn run(&mut self, area: &'static str, mut input: Json, now_ms: u64) -> Json {
        input["time_ms"] = now_ms.to_string().into();
        input["seal"] = self.random.hex(56).into();
        let result = run(area, input.clone()).unwrap();
        match result.get("error") {
            Some(error) => self.count(format!("{area}: {}", text(error))),
            None => self.count(area),
        }
        if let Some(file) = result["saved"].get("file") {
            let device = text(&result["saved"]["device_id"]).to_owned();
            self.old.push((device, text(file).to_owned()));
        }
        self.keep_passkeys(&input, &result);
        self.steps.push(Step {
            area,
            input,
            result: result.clone(),
        });
        result
    }

    /// No step loses a passkey: one that was in the vault, or in the backup that is restored, is there
    /// afterwards, or its entry was erased.
    fn keep_passkeys(&mut self, input: &Json, result: &Json) {
        let file = |json: &Json| json["file"].as_str().map(look);
        let Some(after) = file(&result["saved"]) else {
            return;
        };
        let before = file(&input["vault"]).or_else(|| file(&input["backup"]));
        for (id, entry) in before.into_iter().flat_map(|before| before.entries) {
            let Some(made) = self.passkeys.get(&id) else {
                continue;
            };
            assert_eq!(credential_id(&id, &entry).as_ref(), Some(made));
            match after.entries.get(&id) {
                Some(entry) => assert_eq!(credential_id(&id, entry).as_ref(), Some(made)),
                None => assert!(after.erased.contains_key(&id), "{id:?} is lost"),
            }
        }
        let locked = |entry: &&Entry| {
            matches!(entry.fields.get(&17), Some(Field::History(history))
                if matches!(history.current(), Some((_, version))
                    if matches!(version.value, Value::Bytes(_))))
        };
        if after.entries.values().any(|entry| locked(&entry)) {
            self.count("step with a sealed passkey");
        }
    }

    /// A step of a device, which saves the result.
    fn step(&mut self, at: usize, area: &'static str, mut input: Json) -> Json {
        let device = &self.devices[at];
        input["vault"] = device.saved.clone();
        if device.knows_storage_time {
            input["storage_ms"] = self.now_ms.to_string().into();
        }
        let result = self.run(area, input, self.now_ms + device.ahead_ms);
        if let Some(saved) = result.get("saved") {
            let mut saved = saved.clone();
            if saved.get("file").is_none() {
                saved["file"] = self.devices[at].saved["file"].clone();
            }
            self.devices[at].saved = cleaned(saved);
        }
        result
    }

    fn add(&mut self, saved: Json) {
        // Some clocks are a little ahead, and few of them too far.
        let ahead_ms = match self.random.below(8) {
            0..=4 => 0,
            5 | 6 => self.random.next() % DAY,
            _ => 3 * DAY,
        };
        let knows_storage_time = self.random.percent(40);
        self.devices.push(Device {
            saved: cleaned(saved),
            ahead_ms,
            knows_storage_time,
        });
    }

    fn shared(&self, at: usize) -> Shared {
        look(text(&self.devices[at].saved["file"]))
    }

    fn id(&self, at: usize) -> String {
        text(&self.devices[at].saved["device_id"]).to_owned()
    }

    /// Random things, until there are this many steps.
    pub fn act_until(&mut self, steps: usize) {
        while self.steps.len() < steps {
            self.now_ms += match self.random.below(6) {
                0..=2 => self.random.next() % MINUTE,
                3 | 4 => self.random.next() % (60 * MINUTE),
                _ => self.random.next() % DAY,
            };
            let at = self.random.below(self.devices.len());
            match self.random.below(100) {
                0..=35 => self.edit(at),
                36 | 37 => self.write_later(at),
                38 | 39 => self.clean_up(at),
                40..=74 => self.sync(at),
                75..=78 => self.export(at),
                79..=81 => self.add_device(),
                82..=83 => self.copy_device(at),
                84..=85 => self.go_back(at),
                86..=89 => self.spoil(),
                90..=93 => self.bring_back(at),
                94..=95 => self.leave(at),
                96..=97 => self.remove(at),
                98 => self.forge(),
                _ => self.write_later(at),
            }
        }
    }

    /// One edit. Sometimes it is refused.
    fn edit(&mut self, at: usize) {
        let shared = self.shared(at);
        let entries: Vec<_> = shared.entries.iter().collect();
        let action = match self.random.pick(&entries) {
            Some((id, entry)) if !self.random.percent(25) => self.edit_of(&hex(&id.0), entry),
            _ => self.other_edit(),
        };
        let mut input = json!({ "do": action });
        self.unlock_values(&mut input);
        let result = self.step(at, "edit", input);
        for action in ["lock", "unlock"] {
            if action_of(&self.steps) == action && result.get("shared").is_some() {
                self.count(format!("done: {action}"));
            }
        }
    }

    /// Mostly the user gives the password for locked entries.
    fn unlock_values(&mut self, input: &mut Json) {
        // The core cannot lock or unlock without a key.
        let action = &input["do"];
        let is_lock = action.get("lock").or(action.get("unlock")).is_some();
        if self.random.percent(80) || is_lock {
            input["lock_key"] = hex(&lock_key()).into();
            input["nonces"] = (0..300).map(|_| self.random.hex(24)).collect();
            input["spare_nonces"] = true.into();
        }
    }

    fn other_edit(&mut self) -> Json {
        let name = self.word();
        match self.random.below(13) {
            12 => self.import(),
            0 => json!({ "rename_vault": name }),
            1 => json!({ "rename_device": name }),
            2 => json!({ "new_kit": { "type": 2, "random": self.random.hex(4) } }),
            3 => json!({ "new_kit": {
                "type": 1,
                "recovery_code": self.random.hex(16),
                "slot_salt": self.random.hex(32),
                "nonce": self.random.hex(24),
                "random": self.random.hex(4),
            } }),
            _ => {
                let kind = 1 + self.random.below(3);
                let mut changes = vec![json!({ "field": 1, "value": format!("t:{name}") })];
                let id = self.random.hex(16);
                let has_passkey = kind == 2 && self.random.percent(70);
                if has_passkey {
                    let passkey = self.passkey(&id);
                    changes.push(json!({ "passkey": passkey }));
                }
                if !has_passkey || self.random.percent(30) {
                    changes.push(self.change(kind, true));
                }
                json!({ "add": { "id": id, "type": kind, "changes": changes } })
            }
        }
    }

    /// The passkey of this new entry. Often there is another one for the same account.
    fn passkey(&mut self, entry: &str) -> Json {
        let credential_id = self.random.hex(16);
        let id = EntryId(unhex(entry).try_into().unwrap());
        self.passkeys.insert(id, unhex(&credential_id));
        self.count("passkey made");
        let user = self.word();
        let prf_secret = self.random.percent(50).then(|| self.random.hex(32));
        json!([
            "1",
            format!("h:{credential_id}"),
            "t:login.example",
            format!("h:{}", hex(user.as_bytes())),
            format!("h:{}", self.random.hex(32)),
            prf_secret.map(|secret| format!("h:{secret}")),
            self.random.below(2).to_string(),
            format!("t:{user}"),
            "t:",
            self.now_ms.to_string(),
        ])
    }

    /// So many entries that removing them is a large removal.
    fn import(&mut self) -> Json {
        let entries: Vec<_> = (0..12)
            .map(|_| {
                let id = self.random.hex(16);
                let mut changes = vec![
                    json!({ "field": 1, "value": format!("t:{}", self.random.hex(4)) }),
                    self.change(2, true),
                ];
                if self.random.percent(20) {
                    changes.push(json!({ "passkey": self.passkey(&id) }));
                }
                json!({ "id": id, "type": 2, "changes": changes })
            })
            .collect();
        json!({ "import": entries })
    }

    /// Puts most entries in the trash, and erases some.
    fn clean_up(&mut self, at: usize) {
        let shared = self.shared(at);
        for (id, entry) in shared.entries.iter().take(20) {
            if entry.in_trash() || self.random.percent(5) {
                continue;
            }
            self.step(at, "edit", json!({ "do": { "trash": hex(&id.0) } }));
            if self.random.percent(50) {
                self.step(at, "edit", json!({ "do": { "erase": hex(&id.0) } }));
            }
        }
    }

    /// One of a few words, so that values are often equal.
    fn word(&mut self) -> String {
        ["red", "blue", "green", "black", "white"][self.random.below(5)].to_owned()
    }

    /// A value for an entry of this type.
    fn change(&mut self, kind: usize, secret: bool) -> Json {
        let word = format!("t:{}", self.word());
        if secret || self.random.percent(50) {
            return match kind {
                1 => {
                    let secret = format!("h:{}", hex(word.as_bytes()));
                    json!({ "field": 6, "value": [secret, "1", "6", "30"] })
                }
                3 => json!({ "field": 8, "value": word }),
                _ => json!({ "field": 7, "value": word }),
            };
        }
        if kind != 3 && self.random.percent(25) {
            // Few ids, so that devices often mean the same code.
            let id = |number: usize| format!("h:{}", format!("{number:02x}").repeat(16));
            if self.random.percent(50) {
                self.count("recovery code used");
                return json!({ "used_code": id(self.random.below(4)) });
            }
            self.count("recovery codes written");
            let mut codes = vec![];
            for number in 0..4 {
                if self.random.percent(60) {
                    codes.push(json!([id(number), word, self.random.percent(20)]));
                }
            }
            return json!({ "codes": codes });
        }
        match self.random.below(6) {
            0 => json!({ "field": 1, "value": word }),
            1 => json!({ "field": 2, "value": word }),
            2 => json!({ "field": 2, "value": null }),
            3 => json!({ "field": 4, "value": self.random.below(360).to_string() }),
            4 => json!({ "field": 5, "value": word }),
            _ => {
                let address = format!("https://{}.example", self.word());
                let value = [json!("0"), json!("1"), Json::Null][self.random.below(3)].clone();
                json!({ "address": address, "value": value })
            }
        }
    }

    fn edit_of(&mut self, id: &str, entry: &Entry) -> Json {
        if entry.in_trash() {
            let action = ["restore", "erase", "erase", "trash"][self.random.below(4)];
            return json!({ action: id });
        }
        let histories: Vec<_> = { entry.fields.iter() }
            .filter_map(|(number, field)| match field {
                Field::History(history) if matches!(number, 5..=8 | 17 | 18) => {
                    Some((*number, history))
                }
                _ => None,
            })
            .collect();
        let kind = usize::try_from(entry.kind).unwrap_or(2);
        match (self.random.below(16), self.random.pick(&histories)) {
            (0, Some((field, _))) => json!({ "clear": { "id": id, "field": field } }),
            (1 | 2, Some((field, history))) => {
                let stamps: Vec<_> = history
                    .unreplaced()
                    .iter()
                    .map(|(stamp, _)| **stamp)
                    .collect();
                let Some(stamp) = self.random.pick(&stamps) else {
                    return json!({ "trash": id });
                };
                let version = json!([
                    stamp.tick.to_string(),
                    format!("h:{}", hex(&stamp.device.0))
                ]);
                json!({ "pick": { "id": id, "field": field, "version": version } })
            }
            (3 | 4, _) => json!({ "trash": id }),
            (5 | 6, _) => json!({ "lock": id }),
            (7, _) => json!({ "unlock": id }),
            _ => {
                let change = self.change(kind, false);
                json!({ "change": { "id": id, "changes": [change] } })
            }
        }
    }

    /// The files that a device reads: some are left out, and some are older ones.
    fn read(&mut self) -> (Vec<Json>, Option<Vec<String>>) {
        let listed: Vec<_> = self.storage.keys().cloned().collect();
        let mut files = vec![];
        for (device, file) in self.storage.clone() {
            if self.random.percent(5) {
                continue;
            }
            files.push(json!({ "device_id": device, "file": file }));
        }
        let is_known = !self.random.percent(10);
        (files, is_known.then_some(listed))
    }

    fn round(&mut self, at: usize) -> Option<()> {
        let (files, listed) = self.read();
        let mut input = json!({ "files": files, "new_id": self.random.hex(8) });
        if let Some(listed) = listed {
            input["listed"] = json!(listed);
        }
        if self.random.percent(20) {
            let removed = self.shared(at).devices.into_iter();
            let removed = removed.filter(|(_, record)| record.contains_key(&4));
            input["wanted"] = removed.map(|(id, _)| hex(&id)).collect();
        }
        let mut answers = vec![];
        for _ in 0..4 {
            input["answers"] = json!(answers);
            let result = self.step(at, "round", input.clone());
            for report in result["reports"].as_array().into_iter().flatten() {
                self.count(text(&report[0]));
            }
            let outcome = result
                .get("outcome")
                .map_or("error", |outcome| text(outcome));
            self.count(format!("round: {outcome}"));
            match outcome {
                "complete" => return Some(()),
                "waits" => {
                    for asked in result["asked"].as_array().unwrap() {
                        let keep = self.random.percent(50);
                        answers.push(json!({ "id": asked[0], "shown": asked[1], "keep": keep }));
                    }
                }
                _ => return None,
            }
        }
        None
    }

    /// A round and an upload, with everything that can go wrong between them.
    fn sync(&mut self, at: usize) {
        if self.devices[at].saved["removed"] == true || self.round(at).is_none() {
            return;
        }
        let need = self.step(at, "upload", json!({}));
        if need["upload"] != "now" && self.random.percent(80) {
            return;
        }
        let device = self.id(at);
        let stored = self.storage.get(&device).cloned();
        let stored = stored.map(|file| json!({ "device_id": device, "file": file }));
        let next = self.step(at, "upload", json!({ "do": "check", "stored": stored }));
        match next["next"].as_str() {
            Some("continue") => {}
            Some("round") if self.round(at).is_some() => {}
            _ => return,
        }
        self.step(at, "upload", json!({ "do": "start" }));
        if self.random.percent(10) {
            return;
        }
        self.arrive(at);
        if !self.random.percent(10) {
            self.step(at, "upload", json!({ "do": "finish" }));
        }
    }

    fn arrive(&mut self, at: usize) {
        let file = text(&self.devices[at].saved["file"]).to_owned();
        self.storage.insert(self.id(at), file);
    }

    fn export(&mut self, at: usize) {
        self.step(at, "upload", json!({ "do": "export" }));
        let file = text(&self.devices[at].saved["file"]).to_owned();
        self.old.push((self.id(at), file));
    }

    /// A new device joins, or restores an old file.
    fn add_device(&mut self) {
        if self.devices.len() >= 6 {
            // It is never seen again.
            let gone = self.random.below(self.devices.len());
            self.devices.remove(gone);
        }
        let mut input = json!({
            "vault_key": hex(&key()),
            "device_id": self.random.hex(8),
            "device_name": self.word(),
        });
        if self.random.percent(50) {
            let (device, file) = self.random.pick(&self.old).unwrap();
            input["backup"] = json!({ "device_id": device, "file": file });
        } else {
            let (files, listed) = self.read();
            input["files"] = json!(files);
            if let Some(listed) = listed {
                input["listed"] = json!(listed);
            }
        }
        let result = self.run("restore", input, self.now_ms);
        if let Some(saved) = result.get("saved") {
            self.add(saved.clone());
        }
    }

    fn copy_device(&mut self, at: usize) {
        self.count("copied device");
        let saved = self.devices[at].saved.clone();
        self.add(saved);
    }

    /// Its disk is that of an older image.
    fn go_back(&mut self, at: usize) {
        let device = self.id(at);
        let own: Vec<_> = { self.old.iter() }
            .filter(|(of, _)| *of == device)
            .cloned()
            .collect();
        if let Some((_, file)) = self.random.pick(&own) {
            self.count("older disk");
            let mark = ["none", "started", "finished"][self.random.below(3)];
            let saved = json!({ "device_id": device, "file": file, "mark": mark });
            self.devices[at].saved = cleaned(saved);
        }
    }

    /// Storage loses, damages or brings back a file.
    fn spoil(&mut self) {
        let places: Vec<_> = self.storage.keys().cloned().collect();
        let Some(place) = self.random.pick(&places) else {
            return;
        };
        self.count("spoiled file");
        let old: Vec<_> = { self.old.iter() }
            .filter(|(of, _)| *of == place)
            .map(|(_, file)| file.clone())
            .collect();
        match (self.random.below(4), self.random.pick(&old)) {
            (0, _) => {
                self.storage.remove(&place);
            }
            (1, _) => {
                let file = self.storage.get_mut(&place).unwrap();
                file.truncate(1000);
            }
            (2, _) => {
                let file = self.storage.get_mut(&place).unwrap();
                file.replace_range(8..12, "0001");
            }
            (_, Some(file)) => {
                self.storage.insert(place, file);
            }
            _ => {}
        }
    }

    /// Compares with an old file, and brings back all that can be.
    fn bring_back(&mut self, at: usize) {
        let copy = if self.random.percent(40) {
            self.locked_copy(at)
        } else {
            let (device, file) = self.random.pick(&self.old).unwrap();
            json!({ "device_id": device, "file": file })
        };
        let mut input = json!({ "copy": copy });
        self.unlock_values(&mut input);
        if input.get("lock_key").is_some() && !self.random.percent(10) {
            input["copy_lock_key"] = hex(&lock_key()).into();
        }
        let mut picked = input.clone();
        // Only bringing back seals something.
        for name in ["nonces", "spare_nonces"] {
            input.as_object_mut().unwrap().remove(name);
        }
        let found = self.step(at, "compare", input);
        let Some(differences) = found["differences"].as_array() else {
            return;
        };
        let mut picks = vec![];
        for difference in differences {
            if difference["can_take"] == true && self.random.percent(60) {
                let mut pick = json!({ "id": difference["id"] });
                if self.random.percent(30)
                    && let Some(Json::Array(fields)) = difference.get("fields")
                    && let Some(mut field) = self.random.pick(fields)
                {
                    field.as_object_mut().unwrap().remove("earlier");
                    pick["fields"] = json!([field]);
                }
                picks.push(pick);
            }
        }
        if !picks.is_empty() {
            self.count("brought back");
        }
        picked["picks"] = json!(picks);
        let locked = |world: &Self| {
            let shared = world.shared(at);
            let is_locked = |entry: &&Entry| {
                matches!(
                    entry.fields.get(&16),
                    Some(Field::Single(_, Value::Uint(1)))
                )
            };
            shared.entries.values().filter(is_locked).count()
        };
        let before = locked(self);
        self.step(at, "compare", picked);
        if locked(self) > before + 1 {
            self.count("brought back: locked several");
        }
        let mark = found["mark"].clone();
        self.step(at, "compare", json!({ "mark": mark }));
    }

    /// What this device would have if it had changed and locked some entries.
    fn locked_copy(&mut self, at: usize) -> Json {
        let ahead_ms = self.devices[at].ahead_ms;
        let mut copy = self.devices[at].saved.clone();
        let entries = self.shared(at).entries;
        let live = entries.iter().filter(|(_, entry)| !entry.in_trash());
        for (id, entry) in live.take(3) {
            let kind = usize::try_from(entry.kind).unwrap_or(2);
            let id = hex(&id.0);
            let change = self.change(kind, true);
            for action in [
                json!({ "change": { "id": id, "changes": [change] } }),
                json!({ "lock": id }),
            ] {
                let mut input = json!({ "vault": copy, "do": action });
                input["lock_key"] = hex(&lock_key()).into();
                input["nonces"] = (0..300).map(|_| self.random.hex(24)).collect();
                input["spare_nonces"] = true.into();
                let result = self.run("edit", input, self.now_ms + ahead_ms);
                if let Some(saved) = result
                    .get("saved")
                    .filter(|saved| saved.get("file").is_some())
                {
                    copy = cleaned(saved.clone());
                }
            }
        }
        json!({ "device_id": copy["device_id"], "file": copy["file"] })
    }

    /// A device with a later version writes secrets that nobody else knows into entries, and in the
    /// place of a passkey something that is none. It changes no passkey that is there.
    fn write_later(&mut self, at: usize) {
        let device = DeviceId([0x77; 8]);
        let (mut shared, notes) = look_inside(text(&self.devices[at].saved["file"]));
        if let Some(before) = &self.later {
            shared = shared.merge(before);
        }
        let mut last = notes.last_tick;
        let ids: Vec<_> = { shared.entries.iter() }
            .filter(|(_, entry)| !entry.in_trash())
            .map(|(id, _)| *id)
            .collect();
        for _ in 0..3 {
            let Some(id) = self.random.pick(&ids) else {
                return;
            };
            let entry = shared.entries.get_mut(&id).unwrap();
            let mut number = [17_u8, 18, 19, 255][self.random.below(4)];
            if self.passkeys.contains_key(&id) && number == 17 {
                number = 19;
            }
            let word = self.word();
            let value = match self.random.below(6) {
                0 => Value::Null,
                1 => Value::Text(String::new()),
                2 => Value::Array(vec![Value::Bytes(word.into_bytes()), Value::Uint(1)]),
                _ => Value::Text(word),
            };
            // Mostly as the entry is, but it can also be a device that had not heard of the lock.
            let is_locked = entry
                .fields
                .get(&16)
                .is_some_and(|field| matches!(field, Field::Single(_, Value::Uint(1))));
            let seals = is_locked != self.random.percent(15) && value != Value::Text(String::new());
            let value = if seals {
                sealed(&id, number, &unhex(&self.random.hex(24)), &value)
            } else {
                value
            };
            self.count(if seals {
                "later: sealed"
            } else {
                "later: plain"
            });
            let number = u64::from(number);
            if let Some(Field::History(history)) = entry.fields.get(&number)
                && let Some((stamp, _)) = history.current()
            {
                last = last.max(stamp.tick);
            }
            last = next_tick(Some(self.now_ms), last).unwrap();
            let stamp = Stamp { tick: last, device };
            let empty = || Value::Array(vec![]);
            let new = Value::Array(vec![Value::Uint(1), empty(), empty()]);
            let Field::History(mut new) = Field::from_value(new).unwrap() else {
                panic!("not a history");
            };
            match entry.fields.get_mut(&number) {
                Some(Field::History(history)) if !self.random.percent(20) => {
                    history.write(stamp, value).unwrap();
                }
                before => {
                    // At the same time as somebody else, if there is a history.
                    new.write(stamp, value).unwrap();
                    let new = Field::History(new);
                    let joined = match before {
                        Some(before @ Field::History(_)) => before.join(&new),
                        _ => new,
                    };
                    entry.fields.insert(number, joined);
                }
            }
            entry.included.add(&stamp);
        }
        let contents = encode_body(&shared, &Notes::default(), device).unwrap();
        self.later = Some(shared);
        self.store(
            device.0,
            u64::try_from(self.steps.len()).unwrap(),
            contents.to_vec(),
        );
    }

    /// Puts a file into the storage that no step wrote.
    fn store(&mut self, device: [u8; 8], sequence: u64, contents: Vec<u8>) {
        let source = Source {
            vault: VAULT.0,
            key: key().try_into().unwrap(),
            device,
            sequence,
            min_reader: 1,
            salt: [1; 32],
            nonce: [2; 24],
            slots: unhex(SMALL_SLOTS),
            contents,
        };
        self.storage.insert(hex(&device), hex(&source.file()));
    }

    /// The device leaves this storage, with a notice.
    fn leave(&mut self, at: usize) {
        let action = ["moved", "fresh keys"][self.random.below(2)];
        let result = self.step(at, "upload", json!({ "do": action }));
        if result.get("saved").is_some() {
            self.step(at, "upload", json!({ "do": "start" }));
            self.arrive(at);
        }
    }

    fn remove(&mut self, at: usize) {
        let known: Vec<_> = { self.devices.iter() }
            .map(|device| text(&device.saved["device_id"]).to_owned())
            .collect();
        let other = self.random.pick(&known).unwrap();
        // Nothing changes then, and the spec leaves it open whether that is saved.
        let record = self.shared(at).devices.remove(&unhex(&other));
        if record.is_some_and(|record| record.contains_key(&4)) {
            return;
        }
        self.step(at, "edit", json!({ "do": { "remove_device": other } }));
    }

    /// Whoever has the vault key writes a file with anything in it.
    fn forge(&mut self) {
        self.count("forged file");
        let mut contents = vec![];
        // The last ticks would end all edits. The vectors have that.
        while contents.is_empty() || contents.windows(7).any(|bytes| bytes == LAST_TICKS) {
            contents = encoded(&body().new_tree(&mut self.runner).unwrap().current());
        }
        let sequence = 1 + self.random.next() % 100;
        self.store([0x99; 8], sequence, contents);
    }
}

/// The last ticks of all begin with these bytes.
const LAST_TICKS: [u8; 7] = [0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];

/// A password slot that no password opens, and an empty recovery slot, with old stamps.
const SMALL_SLOTS: &str = concat!(
    "01",
    "00000000000000000000000000000000",
    "0000000000000001",
    "a1a1a1a1a1a1a1a1",
    "000000b9",
    "01",
    "0000000000000000000000000000000000000000000000000000000000000000",
    "0000000000000000000000000000000000000000000000000000000000000000",
    "0000000000000000000000000000000000000000000000000000000000000000",
    "0000000000000000000000000000000000000000000000000000000000000000",
    "0000000000000000000000000000000000000000000000000000000000000000",
    "000000000000000000000000000000000000000000000000",
    "02",
    "00000000000000000000000000000000",
    "0000000000000001",
    "a1a1a1a1a1a1a1a1",
    "00000000",
);

/// What the next step gets: `null` and `none` are left out there.
fn cleaned(mut saved: Json) -> Json {
    let fields = saved.as_object_mut().unwrap();
    fields.retain(|_, value| !value.is_null() && *value != "none" && *value != false);
    saved
}

/// What the last step was asked to do.
fn action_of(steps: &[Step]) -> &str {
    let action = steps.last().unwrap().input["do"].as_object().unwrap();
    action.keys().next().unwrap()
}

/// The steps for the command: each file is there once, and its name in its place.
pub fn input_of(steps: &[Step]) -> Json {
    let mut files = BTreeMap::new();
    let inputs: Vec<_> = { steps.iter() }
        .map(|step| {
            let mut input = step.input.clone();
            take_files(&mut input, &mut files);
            json!({ "area": step.area, "input": input })
        })
        .collect();
    json!({ "files": files, "steps": inputs })
}

fn take_files(json: &mut Json, files: &mut BTreeMap<String, Json>) {
    match json {
        Json::Array(items) => items.iter_mut().for_each(|item| take_files(item, files)),
        Json::Object(fields) => {
            for (name, value) in fields {
                if name == "file" {
                    let digest = hex(&fingerprint(text(value).as_bytes())[..8]);
                    files.insert(digest.clone(), value.take());
                    *value = digest.into();
                } else {
                    take_files(value, files);
                }
            }
        }
        _ => {}
    }
}

/// The names of the fields in which two results differ.
pub fn differing(core: &Json, second: &Json) -> BTreeSet<String> {
    let names =
        |json: &Json| -> Vec<String> { json.as_object().unwrap().keys().cloned().collect() };
    let all = names(core).into_iter().chain(names(second));
    all.filter(|name| core.get(name) != second.get(name))
        .collect()
}
