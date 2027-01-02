//! Does with the core what a case about an open vault says, and gives what `expect` must have:
//! vectors/README.md explains it. The generator and the test in
//! `crates/y3p-core/tests/vectors.rs` both use this file. The generator compares the results
//! with those that are written by hand beside the cases.

#![allow(
    clippy::panic_in_result_fn,
    reason = "an `Err` is a result of the core, and a panic is a mistake in a case"
)]

use std::collections::BTreeMap;

use serde_json::{Map, Value as Json, json};
use y3p_core::cbor::{Value, decode, encode};
use y3p_core::crypto::{HashSetting, RecoveryCode, SecretKey, VaultKey};
use y3p_core::{
    Algorithm, Already, Answer, Answers, Approval, ClockCheck, ClockReport, Credential, DeviceId,
    Edit, EntryId, EntryRemoval, EntryType, Env, Error, FieldName, FinishedUpload, Here,
    HistoryField, Join, KitKind, Lock, Locks, NewEntry, NewHeader, NewVault, Notice, OtherCopy,
    OtpSettings, Pairing, Pick, Report, Restored, RoundOutcome, Saved, SavedState, SitePasskey,
    SitePasskeyInfo, SiteRecoveryCode, Slots, Stamp, Storage, StoredFile, ToSave, UploadCheck,
    UploadMark, UploadNeed, UploadStart, Vault, VaultId, check_clock, decode_body, fingerprint,
    next_tick, open_file, seal_file,
};

use crate::notation::{bytes, value};

/// The vault of section 12 of format.md. Its key opens every file here.
pub const VAULT: VaultId = VaultId([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);

/// No clock is this far off and looks right.
const JUMPED: u64 = u64::MAX;

type Fields = Map<String, Json>;

fn key() -> VaultKey {
    let key: Vec<u8> = (0x20..0x40).collect();
    VaultKey::from_bytes(&key).unwrap()
}

/// The time of a case, and the random bytes that it lists, in the order in which the core
/// takes them.
struct Machine {
    now_ms: u64,
    random: Vec<u8>,
    /// Only the crossing test has it: the salt and nonce of the next file.
    seal: Option<Vec<u8>>,
}

impl Machine {
    fn new(now_ms: u64, random: Vec<u8>) -> Self {
        Self {
            now_ms,
            random,
            seal: None,
        }
    }
}

impl Env for Machine {
    fn now_ms(&self) -> u64 {
        self.now_ms
    }

    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
        let rest = self.random.split_off(out.len());
        out.clone_from_slice(&self.random);
        self.random = rest;
        Ok(())
    }
}

// Reading a case. What is read is taken out, so that nothing can be left unused.

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn number(json: &Json) -> u64 {
    json.as_u64()
        .unwrap_or_else(|| json.as_str().unwrap().parse().unwrap())
}

fn raw(json: &Json) -> Vec<u8> {
    bytes(json, &|name| panic!("no file {name}"))
}

fn array<const N: usize>(json: &Json) -> [u8; N] {
    raw(json).try_into().unwrap()
}

fn take(fields: &mut Fields, name: &str) -> Json {
    fields.remove(name).expect(name)
}

fn object(json: Json) -> Fields {
    let Json::Object(fields) = json else {
        panic!("not an object: {json}");
    };
    fields
}

fn items(json: Json) -> Vec<Json> {
    let Json::Array(items) = json else {
        panic!("not an array: {json}");
    };
    items
}

fn flag(fields: &mut Fields, name: &str) -> bool {
    fields.remove(name).is_some_and(|flag| flag == true)
}

fn device(json: &Json) -> DeviceId {
    DeviceId(array(json))
}

fn devices(json: Json) -> Vec<DeviceId> {
    items(json).iter().map(device).collect()
}

fn entry(json: &Json) -> EntryId {
    EntryId(array(json))
}

/// `[tick, device id]`, as a CBOR value.
fn stamp(json: &Json) -> Stamp {
    let device = value(&json[1]).into_bytes().unwrap();
    Stamp {
        tick: number(&json[0]),
        device: DeviceId(device[..].try_into().unwrap()),
    }
}

fn stamp_json(stamp: Stamp) -> Json {
    json!([
        stamp.tick.to_string(),
        format!("h:{}", hex(&stamp.device.0))
    ])
}

/// Text, also a long one in parts.
fn text(json: &Json) -> String {
    match json {
        Json::Array(parts) => parts.iter().map(text).collect(),
        Json::Object(part) => {
            let times = usize::try_from(number(&part["times"])).unwrap();
            text(&part["repeat"]).repeat(times)
        }
        _ => json.as_str().unwrap().to_owned(),
    }
}

/// A CBOR value of a field. A long text is in parts.
fn field_value(json: &Json) -> Value {
    match json {
        Json::Object(_) => Value::Text(text(json)),
        _ => value(json),
    }
}

/// The slots of a file that does not name any. They open with nothing.
fn small_slots() -> Vec<u8> {
    let head = |kind: u8, length: u8| {
        [
            &[kind][..],
            &[0; 16],
            &1_u64.to_be_bytes(),
            &[0xa1; 8],
            &[0, 0, 0, length],
        ]
        .concat()
    };
    [&head(1, 185)[..], &[1], &[0; 184], &head(2, 0)].concat()
}

/// A file that a case has in parts.
struct File {
    vault: VaultId,
    device: DeviceId,
    bytes: Vec<u8>,
}

/// Seals a file with the vault key of format.md, section 12.
fn file(json: Json) -> File {
    let mut fields = object(json);
    let device = device(&take(&mut fields, "device_id"));
    let stored_as = fields.remove("stored_as").map(|id| self::device(&id));
    if let Some(file) = fields.remove("file") {
        assert!(fields.is_empty(), "{fields:?}");
        return File {
            vault: VAULT,
            device,
            bytes: raw(&file),
        };
    }
    let vault = fields
        .remove("vault_id")
        .map_or(VAULT, |id| VaultId(array(&id)));
    let slots = fields
        .remove("slots")
        .map_or_else(small_slots, |slots| raw(&slots));
    let mut body = value(&take(&mut fields, "shared")).into_map().unwrap();
    if let Some(length) = fields.remove("padding") {
        pad(&mut body, number(&length));
    }
    // Shared contents have no key 5, and all others are below it or from 16.
    let notes = value(&take(&mut fields, "notes"));
    let place = body.iter().filter(|(key, _)| *key < 5).count();
    body.insert(place, (5, notes));
    let salt: u8 = array::<1>(&take(&mut fields, "salt"))[0];
    let header = NewHeader {
        min_reader: fields
            .remove("min_reader")
            .map_or(1, |version| number(&version).try_into().unwrap()),
        vault,
        device,
        sequence: number(&take(&mut fields, "sequence")),
        slots: Slots::from_bytes(&slots).unwrap(),
    };
    let env = &mut Machine::new(0, vec![salt; 56]);
    let bytes = seal_file(env, &header, &key(), &encode(&Value::Map(body)).unwrap()).unwrap();
    assert!(fields.is_empty(), "{fields:?}");
    File {
        vault,
        device: stored_as.unwrap_or(device),
        bytes,
    }
}

/// Makes a file long: setting 99 is a text with so many "x", by device A with tick 1.
fn pad(body: &mut [(u64, Value)], length: u64) {
    let (_, Value::Map(settings)) = &mut body[0] else {
        panic!("no settings");
    };
    let text = "x".repeat(length.try_into().unwrap());
    let stamp = vec![Value::Uint(1), Value::Bytes(vec![0xa1; 8])];
    let field = vec![Value::Uint(0), Value::Array(stamp), Value::Text(text)];
    settings.push((99, Value::Array(field)));
}

/// The fingerprint of a file in parts, for the notes of others.
#[allow(dead_code, reason = "only the generator needs it")]
pub fn fingerprint_of(json: &Json) -> [u8; 32] {
    fingerprint(&file(json.clone()).bytes)
}

/// What the client knows about its clock.
struct Clock {
    env: Machine,
    report: ClockReport,
}

fn clock(fields: &mut Fields) -> Clock {
    let now_ms = fields.remove("time_ms").map_or(0, |time| number(&time));
    let storage_ms = fields.remove("storage_ms").map(|time| number(&time));
    let jumped_ms = if flag(fields, "clock_wrong") {
        JUMPED
    } else {
        0
    };
    let mut env = Machine::new(now_ms, vec![]);
    env.seal = fields.remove("seal").map(|seal| raw(&seal));
    Clock {
        env,
        report: ClockReport {
            storage_ms,
            jumped_ms,
        },
    }
}

/// The saved vault of a device.
fn saved(json: Json) -> (Saved, (VaultId, DeviceId)) {
    let mut fields = object(json);
    let mark = match fields.remove("mark").as_ref().and_then(Json::as_str) {
        None => UploadMark::None,
        Some("started") => UploadMark::Started,
        Some("finished") => UploadMark::Finished,
        Some(mark) => panic!("no mark {mark}"),
    };
    let removed = flag(&mut fields, "removed");
    let last_finished = fields.remove("last_finished").map(|last| {
        let mut last = object(last);
        let finished = FinishedUpload {
            content_digest: array(&take(&mut last, "content_digest")),
            at_ms: number(&take(&mut last, "time_ms")),
            repeats: number(&take(&mut last, "repeats")).try_into().unwrap(),
        };
        assert!(last.is_empty(), "{last:?}");
        finished
    });
    let File {
        vault,
        device,
        bytes,
    } = file(Json::Object(fields));
    let state = SavedState {
        file: fingerprint(&bytes),
        mark,
        removed,
        last_finished,
    };
    (Saved { file: bytes, state }, (vault, device))
}

/// An open vault, and what it was right after opening.
struct Opened {
    vault: Vault,
    saved: Saved,
    before: Contents,
    clock: Clock,
}

/// Everything of a vault that other devices or its own next file get.
struct Contents {
    device: DeviceId,
    shared: Json,
    notes: Json,
    slots: Vec<u8>,
    /// The file that was sealed to see that.
    sealed: Option<Saved>,
}

fn unlock(saved: &Saved, place: (VaultId, DeviceId), clock: &Clock) -> Result<Vault, Error> {
    let key = key();
    Vault::unlock(
        &clock.env,
        saved,
        place,
        Credential::Key(&key),
        clock.report,
    )
}

fn open(fields: &mut Fields) -> Opened {
    let mut clock = clock(fields);
    let (saved, place) = saved(take(fields, "vault"));
    let vault = unlock(&saved, place, &clock).unwrap();
    let before = if vault.is_read_only() {
        contents_in(&saved.file, place)
    } else {
        // Sealing one can change what it remembers, so this is another one.
        let mut twin = unlock(&saved, place, &clock).unwrap();
        contents(&mut twin, Some(&saved), &mut clock.env)
    };
    Opened {
        vault,
        saved,
        before,
        clock,
    }
}

fn contents_in(file: &[u8], place: (VaultId, DeviceId)) -> Contents {
    let (header, body) = open_file(file, &key(), Some(place)).unwrap();
    decode_body(&body, header.min_reader, place.1).unwrap();
    let mut pairs = decode(&body).unwrap().into_map().unwrap();
    let at = pairs.iter().position(|(key, _)| *key == 5).unwrap();
    let (_, notes) = pairs.remove(at);
    Contents {
        device: place.1,
        shared: notation_of(&Value::Map(pairs)),
        notes: notation_of(&notes),
        slots: header.slots.to_bytes(),
        sealed: None,
    }
}

/// Seals the vault and reads the file, which has all of it.
fn contents(vault: &mut Vault, saved: Option<&Saved>, env: &mut Machine) -> Contents {
    env.random = env.seal.clone().unwrap_or_else(|| vec![0; 56]);
    let sealed = vault.seal(env, saved).unwrap();
    let contents = contents_in(&sealed.file, (vault.id(), vault.device()));
    Contents {
        sealed: Some(sealed),
        ..contents
    }
}

/// For the crossing test: what the device saves, in the form of `input.vault`. `file` only if
/// it is a new one.
fn note_saved(expect: &mut Json, env: &Machine, after: &Contents, state: Option<SavedState>) {
    if env.seal.is_none() {
        return;
    }
    let sealed = after.sealed.as_ref().unwrap();
    let last = |last: FinishedUpload| {
        json!({
            "content_digest": hex(&last.content_digest),
            "time_ms": last.at_ms.to_string(),
            "repeats": last.repeats,
        })
    };
    let is_new = state.is_none();
    let state = state.unwrap_or(sealed.state);
    expect["saved"] = json!({
        "device_id": hex(&after.device.0),
        "mark": mark(state.mark),
        "removed": state.removed,
        "last_finished": state.last_finished.map(last),
    });
    if is_new {
        expect["saved"]["file"] = hex(&sealed.file).into();
    }
}

/// The notation of `output::json`, which this file cannot use in the test of the core.
fn notation_of(value: &Value) -> Json {
    match value {
        Value::Uint(number) => number.to_string().into(),
        Value::Bytes(bytes) => format!("h:{}", hex(bytes)).into(),
        Value::Text(text) => format!("t:{text}").into(),
        Value::Array(items) => items.iter().map(notation_of).collect(),
        Value::Map(pairs) => {
            let pairs = pairs.iter();
            Json::Object(
                pairs
                    .map(|(key, value)| (key.to_string(), notation_of(value)))
                    .collect(),
            )
        }
        Value::Bool(bool) => (*bool).into(),
        Value::Null => Json::Null,
    }
}

/// What is not the same any more.
fn changes(before: &Contents, after: &Contents) -> Json {
    let mut changes = json!({});
    if after.device != before.device {
        changes["device_id"] = hex(&after.device.0).into();
    }
    if after.shared != before.shared {
        changes["shared"] = after.shared.clone();
    }
    if after.notes != before.notes {
        changes["notes"] = after.notes.clone();
    }
    if after.slots != before.slots {
        changes["slots"] = hex(&after.slots).into();
    }
    changes
}

fn error(error: Error) -> Json {
    json!({ "error": format!("{error:?}") })
}

/// Runs a case of this area. `None` for an area that has no open vault.
pub fn run(area: &str, input: Json) -> Option<Json> {
    let run = match area {
        "clock" => clock_case,
        "site-passkey" => site_ceremony,
        "edit" | "lock" => edit_case,
        "key-search" => key_search,
        "remember" => remember,
        "round" => round,
        "restore" => restore,
        "upload" => upload,
        "compare" => compare,
        "copy" => copy,
        _ => return None,
    };
    let mut fields = object(input);
    let result = run(&mut fields).unwrap_or_else(error);
    assert!(fields.is_empty(), "nothing has used {fields:?}");
    Some(result)
}

// Section 2 of merging.md

fn clock_case(fields: &mut Fields) -> Result<Json, Error> {
    if let Some(last) = fields.remove("last_tick") {
        let clock = clock(fields);
        let is_right = clock.report.jumped_ms == 0;
        let tick = next_tick(is_right.then_some(clock.env.now_ms), number(&last))?;
        return Ok(json!({ "tick": tick.to_string() }));
    }
    if let Some(dates) = fields.remove("latest_dates") {
        let now_ms = number(&take(fields, "time_ms"));
        let last_right = fields.remove("last_right").map(|last| {
            let mut last = object(last);
            let time = number(&take(&mut last, "time_ms"));
            let passed = number(&take(&mut last, "passed_ms"));
            assert!(last.is_empty(), "{last:?}");
            time + passed
        });
        let report = ClockReport {
            storage_ms: fields.remove("storage_ms").map(|time| number(&time)),
            jumped_ms: last_right.map_or(0, |right| right.abs_diff(now_ms)),
        };
        let dates: Vec<_> = items(dates).iter().map(number).collect();
        let wrong = check_clock(now_ms, &dates, report) == ClockCheck::Wrong;
        return Ok(json!({ "clock_wrong": wrong }));
    }
    let opened = open(fields);
    Ok(json!({
        "notes": opened.before.notes,
        "clock_wrong": opened.vault.clock() == ClockCheck::Wrong,
    }))
}

// Section 6 of merging.md

fn otp(value: Value) -> OtpSettings {
    let parts = value.into_array().unwrap();
    let [
        Value::Bytes(secret),
        Value::Uint(algorithm),
        Value::Uint(digits),
        Value::Uint(period),
    ] = &parts[..]
    else {
        panic!("not a one-time code");
    };
    OtpSettings {
        secret: secret.clone().into(),
        algorithm: match algorithm {
            1 => Algorithm::Sha1,
            2 => Algorithm::Sha256,
            3 => Algorithm::Sha512,
            _ => panic!("no algorithm {algorithm}"),
        },
        digits: (*digits).try_into().unwrap(),
        period: (*period).try_into().unwrap(),
    }
}

/// The parts of field 17, and then what only field 257 has.
fn site_passkey(value: Value) -> SitePasskey {
    let parts = value.into_array().unwrap();
    let [
        Value::Uint(algorithm),
        Value::Bytes(credential_id),
        Value::Text(rp_id),
        Value::Bytes(user_handle),
        Value::Bytes(private_key),
        prf_secret,
        Value::Uint(counter),
        Value::Text(user_name),
        Value::Text(display_name),
        Value::Uint(created_ms),
    ] = &parts[..]
    else {
        panic!("not a passkey");
    };
    SitePasskey {
        credential_id: credential_id.clone(),
        algorithm: (*algorithm).try_into().unwrap(),
        private_key: private_key.clone().into(),
        prf_secret: prf_secret.clone().into_bytes(),
        counts_by_time: *counter == 1,
        rp_id: rp_id.clone(),
        user_handle: user_handle.clone(),
        user_name: user_name.clone().into(),
        display_name: display_name.clone().into(),
        created_ms: *created_ms,
    }
}

/// What is readable of a passkey, as field 257 has it.
fn passkey_info(info: &SitePasskeyInfo) -> Json {
    json!([
        info.algorithm.to_string(),
        format!("h:{}", hex(&info.credential_id)),
        format!("t:{}", info.rp_id),
        format!("h:{}", hex(&info.user_handle)),
        format!("t:{}", *info.user_name),
        format!("t:{}", *info.display_name),
        info.created_ms.to_string(),
    ])
}

/// One change of an entry: `{field, value}`, `{address, value}`, `{passkey}`, `{codes}` with
/// `[id, text, used]` for each recovery code, or `{used_code}` with an id.
fn edit(json: Json) -> Edit {
    let mut fields = object(json);
    if let Some(parts) = fields.remove("passkey") {
        assert!(fields.is_empty(), "{fields:?}");
        return Edit::SitePasskey(site_passkey(field_value(&parts)));
    }
    let code_id = |id: &Json| match &field_value(id) {
        Value::Bytes(id) => <[u8; 16]>::try_from(&id[..]).unwrap(),
        _ => panic!("no id"),
    };
    if let Some(codes) = fields.remove("codes") {
        assert!(fields.is_empty(), "{fields:?}");
        let code = |code: Json| SiteRecoveryCode {
            id: code_id(&code[0]),
            text: field_value(&code[1]).into_text().unwrap(),
            used: code[2].as_bool().unwrap(),
        };
        return Edit::SiteRecoveryCodes(items(codes).into_iter().map(code).collect());
    }
    if let Some(id) = fields.remove("used_code") {
        assert!(fields.is_empty(), "{fields:?}");
        return Edit::SiteRecoveryCodeUsed(code_id(&id));
    }
    let new = field_value(&take(&mut fields, "value"));
    let string = |value: Value| value.into_text().unwrap();
    let optional = |value: Value| match value {
        Value::Null => None,
        text => text.into_text(),
    };
    let edit = if let Some(address) = fields.remove("address") {
        let address = text(&address).into();
        match new {
            Value::Null => Edit::RemoveWebsite(address),
            covers => Edit::AddWebsite {
                address,
                subdomains: covers == Value::Uint(1),
            },
        }
    } else {
        match (number(&take(&mut fields, "field")), new) {
            (1, name) => Edit::Name(string(name)),
            (2, account) => Edit::Account(optional(account)),
            (3, icon) => Edit::Icon(optional(icon)),
            (4, Value::Uint(hue)) => Edit::IconHue(Some(hue.try_into().unwrap())),
            (4, _) => Edit::IconHue(None),
            (5, notes) => Edit::Notes(string(notes)),
            (6, code) => Edit::Otp(otp(code)),
            (7, password) => Edit::Password(string(password)),
            (8, token) => Edit::Token(string(token)),
            (9, Value::Uint(day)) => Edit::TokenExpiry(Some(day)),
            (9, _) => Edit::TokenExpiry(None),
            (field, _) => panic!("no field {field}"),
        }
    };
    assert!(fields.is_empty(), "{fields:?}");
    edit
}

fn edits(json: Json) -> Vec<Edit> {
    items(json).into_iter().map(edit).collect()
}

fn entry_type(json: &Json) -> EntryType {
    match number(json) {
        1 => EntryType::Code,
        2 => EntryType::Password,
        3 => EntryType::Token,
        kind => panic!("no type {kind}"),
    }
}

fn history_field(json: &Json) -> HistoryField {
    match number(json) {
        5 => HistoryField::Notes,
        6 => HistoryField::Otp,
        7 => HistoryField::Password,
        8 => HistoryField::Token,
        17 => HistoryField::SitePasskey,
        18 => HistoryField::SiteRecoveryCodes,
        field => panic!("no history in field {field}"),
    }
}

/// Entries of another app, and the ids that they get.
fn new_entries(json: Json) -> (Vec<NewEntry>, Vec<u8>) {
    let mut ids = vec![];
    let entries = items(json).into_iter().map(|json| {
        let mut fields = object(json);
        if let Some(id) = fields.remove("id") {
            ids.extend(raw(&id));
        }
        let entry = NewEntry {
            kind: entry_type(&take(&mut fields, "type")),
            edits: edits(take(&mut fields, "changes")),
        };
        assert!(fields.is_empty(), "{fields:?}");
        entry
    });
    (entries.collect(), ids)
}

fn setting(fields: &mut Fields) -> HashSetting {
    match number(&take(fields, "setting")) {
        1 => HashSetting::Standard,
        2 => HashSetting::LowMemory,
        setting => panic!("no setting {setting}"),
    }
}

/// The random bytes of a new password slot, and then of a kit, in the order of the core.
fn password_random(fields: &mut Fields) -> Vec<u8> {
    ["hash_salt", "slot_salt", "nonce"]
        .iter()
        .flat_map(|name| raw(&take(fields, name)))
        .collect()
}

fn kit(json: Json) -> (KitKind, Vec<u8>) {
    let mut fields = object(json);
    let kind = match number(&take(&mut fields, "type")) {
        1 => KitKind::Normal,
        _ => KitKind::Strict,
    };
    let names: &[&str] = match kind {
        KitKind::Normal => &["recovery_code", "slot_salt", "nonce", "random"],
        KitKind::Strict => &["random"],
    };
    let random = names.iter().flat_map(|name| raw(&take(&mut fields, name)));
    let random = random.collect();
    assert!(fields.is_empty(), "{fields:?}");
    (kind, random)
}

fn new_vault(mut fields: Fields, mut clock: Clock) -> Result<Json, Error> {
    let kit = fields.remove("kit").map(kit);
    let mut random: Vec<u8> = ["vault_id", "device_id", "vault_key", "lock_key"]
        .iter()
        .flat_map(|name| raw(&take(&mut fields, name)))
        .collect();
    random.extend(password_random(&mut fields));
    let kind = kit.map(|(kind, bytes)| {
        random.extend(bytes);
        kind
    });
    clock.env.random = random;
    let [password, vault_name, device_name] =
        ["password", "name", "device_name"].map(|name| text(&take(&mut fields, name)));
    let new = NewVault {
        password: &password,
        setting: setting(&mut fields),
        vault_name: &vault_name,
        device_name: &device_name,
        kit: kind,
    };
    assert!(fields.is_empty(), "{fields:?}");
    let (mut vault, _) = Vault::create(&mut clock.env, &new, clock.report)?;
    assert!(clock.env.random.is_empty());
    let made = contents(&mut vault, None, &mut clock.env);
    Ok(json!({ "shared": made.shared, "notes": made.notes, "slots": hex(&made.slots) }))
}

fn found_already(already: &Already) -> Json {
    match already {
        Already::No => json!("no"),
        Already::Same(id) => json!({ "same": hex(&id.0) }),
        Already::SameName(id) => json!({ "same_name": hex(&id.0) }),
        Already::Repeated(index) => json!({ "repeated": index }),
        Already::Invalid(found) => error(*found),
    }
}

fn edit_case(fields: &mut Fields) -> Result<Json, Error> {
    let mut action = object(take(fields, "do"));
    if let Some(new) = action.remove("new_vault") {
        return new_vault(object(new), clock(fields));
    }
    let Opened {
        mut vault,
        saved,
        before,
        mut clock,
    } = open(fields);
    if action.remove("look_up_kit").is_some() {
        let kit = vault.kit().map(|kit| {
            let kind = if kit.kind == KitKind::Normal {
                "1"
            } else {
                "2"
            };
            json!([format!("t:{}", *kit.id), kind, kit.created_ms.to_string()])
        });
        return Ok(json!({ "kit": kit }));
    }
    if let Some(entries) = action.remove("find") {
        let found = vault.look_for(&new_entries(entries).0)?;
        return Ok(json!({ "found": found.iter().map(found_already).collect::<Json>() }));
    }
    if let Some(show) = action.remove("show") {
        let field = history_field(&show["field"]);
        let id = entry(&show["id"]);
        let versions = match lock_of(fields, "lock_key", VAULT) {
            Some(lock) => vault.reveal_locked(&lock.entry(id), field)?,
            None => vault.reveal(id, field)?,
        };
        let versions = versions.iter().map(|version| {
            let is_shown = !version.unreadable && !version.locked;
            let value = is_shown.then(|| match &version.site_passkey {
                Some(info) => passkey_info(info),
                None => match &version.recovery_codes {
                    Some(codes) => {
                        let code = |code: &SiteRecoveryCode| {
                            let id = format!("h:{}", hex(&code.id));
                            json!([id, format!("t:{}", *code.text), code.used])
                        };
                        codes.iter().map(code).collect()
                    }
                    None => format!("t:{}", *version.value).into(),
                },
            });
            json!([stamp_json(version.stamp), value])
        });
        return Ok(json!({ "versions": versions.collect::<Json>() }));
    }
    let lock = lock_of(fields, "lock_key", VAULT);
    let env = &mut clock.env;
    let (nonces, has_spare) = nonces(fields);
    env.random = nonces;
    if let Some(add) = action.remove("add") {
        let mut add = object(add);
        env.random = raw(&take(&mut add, "id"));
        let kind = entry_type(&take(&mut add, "type"));
        let edits = edits(take(&mut add, "changes"));
        assert!(add.is_empty(), "{add:?}");
        let added = vault.add_entry(env, kind, edits);
        added?;
    } else if let Some(entries) = action.remove("import") {
        let (entries, ids) = new_entries(entries);
        env.random = ids;
        vault.add_entries(env, entries)?;
    } else if let Some(change) = action.remove("change") {
        let mut change = object(change);
        let id = entry(&take(&mut change, "id"));
        let edits = edits(take(&mut change, "changes"));
        assert!(change.is_empty(), "{change:?}");
        match &lock {
            Some(lock) => vault.edit_locked(env, &lock.entry(id), edits)?,
            None => vault.edit(env, id, edits)?,
        }
    } else if let Some(pick) = action.remove("pick") {
        let id = entry(&pick["id"]);
        let field = history_field(&pick["field"]);
        let version = stamp(&pick["version"]);
        match &lock {
            Some(lock) => vault.choose_version_locked(env, &lock.entry(id), field, version)?,
            None => vault.choose_version(env, id, field, version)?,
        }
    } else if let Some(id) = action.remove("lock") {
        let lock = lock.as_ref().ok_or(Error::Locked)?;
        vault.lock_entry(env, &lock.entry(entry(&id)))?;
    } else if let Some(id) = action.remove("unlock") {
        let lock = lock.as_ref().ok_or(Error::Locked)?;
        vault.unlock_entry(env, &lock.entry(entry(&id)))?;
    } else if let Some(clear) = action.remove("clear") {
        vault.clear_history(env, entry(&clear["id"]), history_field(&clear["field"]))?;
    } else if let Some(id) = action.remove("trash") {
        vault.trash(env, entry(&id))?;
    } else if let Some(id) = action.remove("restore") {
        vault.restore(env, entry(&id))?;
    } else if let Some(id) = action.remove("erase") {
        vault.erase(env, entry(&id))?;
    } else if let Some(name) = action.remove("rename_vault") {
        vault.rename_vault(env, &text(&name))?;
    } else if let Some(name) = action.remove("rename_device") {
        vault.rename_device(env, &text(&name))?;
    } else if let Some(new) = action.remove("change_password") {
        let mut new = object(new);
        env.random = password_random(&mut new);
        let password = text(&take(&mut new, "password"));
        let setting = setting(&mut new);
        assert!(new.is_empty(), "{new:?}");
        vault.change_password(env, Approval::for_tests(&vault), &password, setting)?;
    } else if let Some(new) = action.remove("new_kit") {
        let (kind, random) = kit(new);
        env.random = random;
        vault.new_kit(env, Approval::for_tests(&vault), kind)?;
    } else if let Some(id) = action.remove("remove_device") {
        vault.remove_device(env, device(&id), None)?;
    }
    assert!(action.is_empty(), "nothing does {action:?}");
    assert!(has_spare || env.random.is_empty(), "random bytes are left");
    let old = (!vault.needs_saving()).then_some(saved.state);
    let after = contents(&mut vault, Some(&saved), &mut clock.env);
    let mut expect = changes(&before, &after);
    note_saved(&mut expect, &clock.env, &after, old);
    Ok(expect)
}

/// What the values are sealed with, in their order. In random runs there are more than needed.
fn nonces(fields: &mut Fields) -> (Vec<u8>, bool) {
    let nonces = fields.remove("nonces").map_or(vec![], items);
    let nonces = nonces.iter().flat_map(raw).collect();
    (nonces, flag(fields, "spare_nonces"))
}

/// The lock key of a vault, if the case has it.
fn lock_of(fields: &mut Fields, name: &str, vault: VaultId) -> Option<Lock> {
    let key = fields.remove(name)?;
    Some(y3p_core::test_tools::lock_of(
        vault,
        &self::key(),
        &raw(&key),
    ))
}

// Section 7 of merging.md

fn files(json: Json) -> Vec<File> {
    items(json).into_iter().map(file).collect()
}

fn stored(files: &[File]) -> Vec<StoredFile<'_>> {
    let files = files.iter();
    files
        .map(|file| StoredFile {
            device: file.device,
            bytes: &file.bytes,
        })
        .collect()
}

fn report(report: Report) -> Json {
    let of = |name: &str, device: DeviceId| json!([name, hex(&device.0)]);
    let changed = |name: &str, device: DeviceId, date_ms: u64| {
        json!([name, hex(&device.0), date_ms.to_string()])
    };
    match report {
        Report::Unreadable(device) => of("Unreadable", device),
        Report::NotRecognised(device) => of("NotRecognised", device),
        Report::NeedsNewerVersion(device) => of("NeedsNewerVersion", device),
        Report::OlderThanKnown(device) => of("OlderThanKnown", device),
        Report::DifferentThanKnown(device) => of("DifferentThanKnown", device),
        Report::Missing(device) => of("Missing", device),
        Report::StorageWentBack => json!(["StorageWentBack"]),
        Report::RemovedHere => json!(["RemovedHere"]),
        Report::SlotsNotExpected => json!(["SlotsNotExpected"]),
        Report::Moved {
            device,
            kind,
            date_ms,
        } => json!([
            "Moved",
            hex(&device.0),
            kind.to_string(),
            date_ms.to_string()
        ]),
        Report::RemovedDeviceChanged(device) => of("RemovedDeviceChanged", device),
        Report::PasswordChanged { device, date_ms } => changed("PasswordChanged", device, date_ms),
        Report::KitChanged { device, date_ms } => changed("KitChanged", device, date_ms),
        Report::EntryCameBack(id) => json!(["EntryCameBack", hex(&id.0)]),
    }
}

/// In the order of their text, because the spec gives them none.
fn in_order(reports: impl Iterator<Item = Json>) -> Json {
    let mut reports: Vec<_> = reports.collect();
    reports.sort_by_key(Json::to_string);
    reports.into()
}

fn removal(json: &Json) -> EntryRemoval {
    match json.as_str() {
        Some("trashed") => EntryRemoval::Trashed,
        Some("erased") => EntryRemoval::Erased,
        _ => panic!("no removal {json}"),
    }
}

fn answers(fields: &mut Fields) -> Answers {
    let mut answers = Answers::default();
    if let Some(given) = fields.remove("answers") {
        for given in items(given) {
            let shown = BTreeMap::from([(entry(&given["id"]), removal(&given["shown"]))]);
            let answer = if given["keep"] == true {
                Answer::Keep
            } else {
                Answer::Accept
            };
            answers.add(&shown, answer);
        }
    }
    if let Some(wanted) = fields.remove("wanted") {
        for device in devices(wanted) {
            answers.merge_removed(device);
        }
    }
    answers
}

fn round(fields: &mut Fields) -> Result<Json, Error> {
    if let Some(copy) = fields.remove("old_slots") {
        let opened = open(fields);
        let old = opened.vault.old_slots(&file(copy).bytes)?;
        return Ok(json!({ "old_password": old.password, "old_kit": old.kit }));
    }
    let files = files(take(fields, "files"));
    let listed = fields.remove("listed").map(devices);
    let answers = answers(fields);
    let new_id = fields.remove("new_id");
    let Opened {
        mut vault,
        saved,
        before,
        mut clock,
    } = open(fields);
    clock.env.random = new_id.iter().flat_map(raw).collect();
    let round = vault.prepare_round(&mut clock.env, &stored(&files), listed.as_deref(), answers);
    let mut round = round?;
    // A random world does not know which round splits.
    let is_done = clock.env.random.is_empty() || clock.env.seal.is_some();
    assert!(is_done, "random bytes are left");

    let shown = |entries: &BTreeMap<EntryId, EntryRemoval>| {
        let entries = entries.iter().map(|(id, removal)| {
            let removal = match removal {
                EntryRemoval::Trashed => "trashed",
                EntryRemoval::Erased => "erased",
            };
            json!([hex(&id.0), removal])
        });
        entries.collect::<Json>()
    };
    let (outcome, asked) = match round.outcome() {
        RoundOutcome::Complete => ("complete", None),
        RoundOutcome::Removed => ("removed", None),
        RoundOutcome::Ask(entries) => ("waits", Some(shown(entries))),
        RoundOutcome::TooLargeToKeep(entries) => ("refused", Some(shown(entries))),
        RoundOutcome::Refused(_) => ("refused", None),
    };
    let refused = match round.outcome() {
        RoundOutcome::Refused(refused) => Some(error(*refused)),
        _ => None,
    };
    let save = vault.finish_round(&mut round, Some(&saved)).unwrap();
    // The spec names the new id in a report, and the core in what is to be saved.
    let new = match save {
        ToSave::AsNewDevice { old, new } => {
            Some(json!(["BecameNewDevice", hex(&old.0), hex(&new.0)]))
        }
        _ => None,
    };
    let mut expect = json!({
        "outcome": outcome,
        "reports": in_order(round.reports().map(report).chain(new)),
        "save": match save {
            ToSave::Nothing => "nothing",
            ToSave::State(_) => "state",
            ToSave::File | ToSave::AsNewDevice { .. } => "file",
        },
    });
    if let Some(asked) = asked {
        expect["asked"] = asked;
    }
    if let Some(Json::Object(refused)) = refused {
        expect.as_object_mut().unwrap().extend(refused);
    }
    if let ToSave::State(state) = save
        && let Some(last) = state.last_finished
    {
        expect["repeats"] = last.repeats.into();
    }
    let after = contents(&mut vault, Some(&saved), &mut clock.env);
    let Json::Object(changed) = changes(&before, &after) else {
        panic!("not an object");
    };
    expect.as_object_mut().unwrap().extend(changed);
    let state = match save {
        ToSave::Nothing => Some(saved.state),
        ToSave::State(state) => Some(state),
        _ => None,
    };
    note_saved(&mut expect, &clock.env, &after, state);
    Ok(expect)
}

/// Notes 2 after a round.
fn remember(fields: &mut Fields) -> Result<Json, Error> {
    let before = fields["vault"]["notes"]["2"].clone();
    let result = round(fields)?;
    assert_eq!(result["outcome"], "complete");
    let notes = result.get("notes").map(|notes| notes["2"].clone());
    Ok(json!({ "known": notes.unwrap_or(before) }))
}

// Section 6 of format.md, and section 10 of merging.md

/// How a vault is opened.
enum Opener {
    Password(String, SecretKey),
    Recovery(RecoveryCode),
    Key(VaultKey),
}

impl Opener {
    fn take(fields: &mut Fields) -> Result<Self, Error> {
        if let Some(password) = fields.remove("password") {
            let secret = SecretKey::from_bytes(&raw(&take(fields, "secret_key")))?;
            return Ok(Self::Password(text(&password), secret));
        }
        if let Some(code) = fields.remove("recovery_code") {
            return Ok(Self::Recovery(RecoveryCode::from_bytes(&raw(&code))?));
        }
        Ok(Self::Key(VaultKey::from_bytes(&raw(&take(
            fields,
            "vault_key",
        )))?))
    }

    fn credential(&self) -> Credential<'_> {
        match self {
            Self::Password(password, secret) => Credential::Password { password, secret },
            Self::Recovery(code) => Credential::Recovery(code),
            Self::Key(key) => Credential::Key(key),
        }
    }
}

/// What a pairing code says about the files.
fn pairing(json: Json) -> Pairing {
    let mut fields = object(json);
    let slots = array(&take(&mut fields, "slots_fingerprint"));
    let known = fields.remove("known").map_or(vec![], items);
    assert!(fields.is_empty(), "{fields:?}");
    let known = known
        .iter()
        .map(|file| (device(&file[0]), number(&file[1]), array(&file[2])));
    Pairing {
        vault: VAULT,
        secret: SecretKey::of(VAULT, &key()),
        storage: Storage::Server {
            address: "https://sync.example".to_owned().into(),
            device_code: "code-1".to_owned().into(),
        },
        slots,
        devices: known.collect(),
    }
}

fn key_search(fields: &mut Fields) -> Result<Json, Error> {
    let files = files(take(fields, "files"));
    let pairing = fields.remove("code").map(pairing);
    let opener = Opener::take(fields)?;
    let env = &mut Machine::new(0, vec![0xee; 8]);
    let join = Join {
        vault: VAULT,
        device: None,
        files: &stored(&files),
        listed: None,
        credential: opener.credential(),
        device_name: "",
        pairing: pairing.as_ref(),
    };
    let joined = Vault::join(env, &join, ClockReport::default())?;
    Ok(json!({ "vault_key": hex(joined.vault.key().as_bytes()) }))
}

fn restore(fields: &mut Fields) -> Result<Json, Error> {
    let mut clock = clock(fields);
    let name = text(&take(fields, "device_name"));
    let id = device(&take(fields, "device_id"));
    let backup = fields.remove("backup").map(file);
    let files = fields.remove("files").map_or(vec![], files);
    let listed = fields.remove("listed").map(devices);
    let pairing = fields.remove("code").map(pairing);
    let opener = Opener::take(fields)?;
    let mut made = if let Some(backup) = backup {
        clock.env.random = id.0.to_vec();
        let credential = opener.credential();
        let env = &mut clock.env;
        match Vault::restore_backup(env, &backup.bytes, credential, &name, clock.report)? {
            Restored::New(made) => *made,
            Restored::ReadOnly(_) => return Ok(json!({ "read_only": true })),
        }
    } else {
        let join = Join {
            vault: VAULT,
            device: Some(id),
            files: &stored(&files),
            listed: listed.as_deref(),
            credential: opener.credential(),
            device_name: &name,
            pairing: pairing.as_ref(),
        };
        Vault::join(&mut clock.env, &join, clock.report)?
    };
    let reports = in_order(made.reports.iter().copied().map(report));
    let not_removed: Json = made.not_removed.iter().map(|id| hex(&id.0)).collect();
    let after = contents(&mut made.vault, None, &mut clock.env);
    assert_eq!(after.device, id);
    let mut expect = json!({
        "reports": reports,
        "shared": after.shared,
        "notes": after.notes,
        "slots": hex(&after.slots),
    });
    note_saved(&mut expect, &clock.env, &after, None);
    if not_removed != json!([]) {
        expect["not_removed"] = not_removed;
    }
    Ok(expect)
}

// Sections 9 and 14 of merging.md, and section 4 of codes.md

fn upload(fields: &mut Fields) -> Result<Json, Error> {
    let action = fields.remove("do");
    let stored = fields.remove("stored");
    let stored = stored.map(|stored| match stored {
        Json::Null => None,
        stored => Some(file(stored).bytes),
    });
    let Opened {
        mut vault,
        saved,
        before,
        mut clock,
    } = open(fields);
    let env = &mut clock.env;
    match action.as_ref().and_then(Json::as_str) {
        None => {
            let need = match vault.needs_upload(env)? {
                UploadNeed::No => json!("no"),
                UploadNeed::Now => json!("now"),
                UploadNeed::After(time) => json!({ "after": time.to_string() }),
                UploadNeed::TooLarge => json!("too large"),
                UploadNeed::Removed => json!("removed"),
                UploadNeed::SaveFirst => panic!("the vault is saved"),
            };
            Ok(json!({ "upload": need }))
        }
        Some("check") => {
            let next = match vault.check_before_upload(stored.unwrap().as_deref())? {
                UploadCheck::Continue(_) => "continue",
                UploadCheck::RoundFirst => "round",
                UploadCheck::NotRecognised => "NotRecognised",
                UploadCheck::NeedsNewerVersion => "NeedsNewerVersion",
            };
            Ok(json!({ "next": next }))
        }
        Some("export") => {
            let state = vault.export_started(&saved)?;
            let saved = Saved { state, ..saved };
            let after = contents(&mut vault, Some(&saved), env);
            let mut expect = changes(&before, &after);
            expect["mark"] = mark(state.mark).into();
            note_saved(&mut expect, env, &after, Some(state));
            Ok(expect)
        }
        Some("start") | Some("finish") => {
            let UploadCheck::Continue(ready) = vault.check_before_upload(None)? else {
                panic!("nothing is in storage");
            };
            let (state, started) = match vault.upload_started(&saved, ready)? {
                UploadStart::Upload(state, started) => (state, started),
                UploadStart::Removed => return Ok(json!({ "upload": "removed" })),
                UploadStart::OtherFile => panic!("nothing else is saved"),
            };
            let mut saved = Saved { state, ..saved };
            let mut finished = None;
            if action.unwrap() == "finish" {
                finished = vault.upload_finished(env, &saved, &started)?;
                saved.state = finished.unwrap_or(state);
            }
            let after = contents(&mut vault, Some(&saved), env);
            let mut expect = changes(&before, &after);
            expect["mark"] = mark(saved.state.mark).into();
            note_saved(&mut expect, env, &after, Some(saved.state));
            if let Some(last) = finished.and_then(|state| state.last_finished) {
                expect["last_finished"] = json!({
                    "content_digest": hex(&last.content_digest),
                    "time_ms": last.at_ms.to_string(),
                    "repeats": last.repeats,
                });
            }
            Ok(expect)
        }
        Some(notice @ ("moved" | "fresh keys")) => {
            let notice = match notice {
                "moved" => Notice::StorageMoved,
                _ => Notice::FreshKeys,
            };
            env.random = vec![0; 56];
            let sealed = vault.seal_notice(env, Some(&saved), notice)?;
            let place = (vault.id(), vault.device());
            let with = contents_in(&sealed.file, place);
            assert!(vault.needs_saving(), "the next file is without it");
            let after = contents(&mut vault, Some(&sealed), env);
            Ok(json!({ "notice": with.notes, "next": after.notes }))
        }
        Some("pairing") => {
            let stored = stored.unwrap().expect("a file");
            let storage = Storage::Server {
                address: String::new().into(),
                device_code: String::new().into(),
            };
            let pairing = vault.pairing(env, Approval::for_tests(&vault), &stored, storage)?;
            let known = pairing.devices.iter().map(|(device, sequence, short)| {
                json!([hex(&device.0), sequence.to_string(), hex(short)])
            });
            Ok(json!({
                "slots_fingerprint": hex(&pairing.slots),
                "known": known.collect::<Json>(),
            }))
        }
        Some(action) => panic!("nothing does {action}"),
    }
}

fn mark(mark: UploadMark) -> &'static str {
    match mark {
        UploadMark::None => "none",
        UploadMark::Started => "started",
        UploadMark::Finished => "finished",
    }
}

// Section 12 of merging.md

fn other_copy(vault: &Vault, json: Json) -> Result<OtherCopy, Error> {
    let is_other = json.get("vault_id").is_some();
    let File {
        vault: id,
        device,
        bytes,
    } = file(json);
    if !is_other {
        return vault.open_copy(&bytes);
    }
    // The open vault from which this one was made, with other keys.
    let state = SavedState::default();
    let saved = Saved { file: bytes, state };
    let clock = Clock {
        env: Machine::new(0, vec![]),
        report: ClockReport::default(),
    };
    Ok(unlock(&saved, (id, device), &clock)?.as_copy())
}

fn field_json(field: &FieldName) -> (&'static str, Json) {
    let number = match field {
        FieldName::Website(address) => return ("address", address.as_str().into()),
        FieldName::Name => 1,
        FieldName::Account => 2,
        FieldName::Icon => 3,
        FieldName::IconHue => 4,
        FieldName::TokenExpiry => 9,
        FieldName::Secret(HistoryField::Notes) => 5,
        FieldName::Secret(HistoryField::Otp) => 6,
        FieldName::Secret(HistoryField::Password) => 7,
        FieldName::Secret(HistoryField::Token) => 8,
        FieldName::Secret(HistoryField::SitePasskey) => 17,
        FieldName::Secret(HistoryField::SiteRecoveryCodes) => 18,
        FieldName::UsedRecoveryCodes => 258,
    };
    ("field", number.into())
}

fn field_name(json: &Json) -> (FieldName, Option<Stamp>) {
    let name = match json.get("address") {
        Some(address) => FieldName::Website(text(address).into()),
        None => match number(&json["field"]) {
            1 => FieldName::Name,
            2 => FieldName::Account,
            3 => FieldName::Icon,
            4 => FieldName::IconHue,
            9 => FieldName::TokenExpiry,
            258 => FieldName::UsedRecoveryCodes,
            _ => FieldName::Secret(history_field(&json["field"])),
        },
    };
    (name, json.get("version").map(stamp))
}

fn compare(fields: &mut Fields) -> Result<Json, Error> {
    let copy = fields.remove("copy");
    let picks = fields.remove("picks");
    let here = lock_of(fields, "lock_key", VAULT);
    let id = copy.as_ref().and_then(|copy| copy.get("vault_id"));
    let id = id.map_or(VAULT, |id| VaultId(array(id)));
    let there = lock_of(fields, "copy_lock_key", id);
    let locks = Locks {
        here: here.as_ref(),
        there: there.as_ref(),
    };
    let (nonces, has_spare) = nonces(fields);
    let mark = fields.remove("mark").map(|mark| {
        let mark = value(&mark);
        encode(&mark).unwrap()
    });
    let Opened {
        mut vault,
        saved,
        before,
        mut clock,
    } = open(fields);
    if let Some(mark) = mark {
        let changed = vault.changed_since(&mark)?;
        let important = changed.important.iter().map(|id| hex(&id.0));
        return Ok(json!({
            "important": important.collect::<Json>(),
            "others": changed.others,
        }));
    }
    let copy = copy.unwrap();
    let is_file_of_vault = copy.get("vault_id").is_none();
    let new_mark = is_file_of_vault.then(|| vault.mark_of(&file(copy.clone()).bytes));
    let copy = other_copy(&vault, copy)?;
    if let Some(picks) = picks {
        let picks: Vec<_> = items(picks)
            .iter()
            .map(|pick| Pick {
                id: entry(&pick["id"]),
                fields: pick
                    .get("fields")
                    .map(|fields| fields.as_array().unwrap().iter().map(field_name).collect()),
            })
            .collect();
        clock.env.random = nonces;
        vault.bring_back(&mut clock.env, &copy, &picks, locks)?;
        assert!(
            has_spare || clock.env.random.is_empty(),
            "random bytes are left"
        );
        let old = (!vault.needs_saving()).then_some(saved.state);
        let after = contents(&mut vault, Some(&saved), &mut clock.env);
        let mut expect = changes(&before, &after);
        note_saved(&mut expect, &clock.env, &after, old);
        return Ok(expect);
    }
    let differences = vault.compare(&copy, locks)?;
    let differences = differences.iter().map(|difference| {
        let (here, is_here) = match difference.here {
            Here::Live => ("live", true),
            Here::InTrash => ("trash", true),
            Here::Erased => ("erased", false),
            Here::Missing => ("missing", false),
        };
        let fields = difference.fields.iter().map(|field| {
            let (name, number) = field_json(&field.field);
            let mut json = json!({ name: number });
            if let Some(version) = field.version {
                json["version"] = stamp_json(version);
            }
            if let Some(earlier) = field.in_history {
                json["earlier"] = stamp_json(earlier);
            }
            json
        });
        let mut json = json!({
            "id": hex(&difference.id.0),
            "here": here,
            "can_take": difference.can_take,
        });
        if is_here {
            json["fields"] = fields.collect();
        }
        json
    });
    let mut expect = json!({ "differences": differences.collect::<Json>() });
    let unknown = [
        ("vault", vault.has_unknown_outside_entries()),
        ("copy", copy.has_unknown_outside_entries()),
    ];
    let unknown: Vec<_> = unknown.iter().filter(|(_, has)| *has).collect();
    if !unknown.is_empty() {
        expect["unknown_in"] = unknown.iter().map(|(what, _)| *what).collect();
    }
    if let Some(mark) = new_mark {
        expect["mark"] = notation_of(&decode(&mark?).unwrap());
    }
    Ok(expect)
}

// Section 13 of merging.md

fn copy(fields: &mut Fields) -> Result<Json, Error> {
    let source = take(fields, "source");
    let ids = fields.remove("ids");
    let ids = ids.map(|ids| items(ids).iter().map(entry).collect::<Vec<_>>());
    let new_ids = fields.remove("new_ids");
    let with_trash = flag(fields, "with_trash");
    let nonces = fields.remove("nonces").map_or(vec![], items);
    let Opened {
        vault: mut target,
        saved: target_saved,
        before,
        mut clock,
    } = open(fields);
    let (saved, place) = saved(source);
    let here = lock_of(fields, "source_lock_key", place.0);
    let there = lock_of(fields, "lock_key", VAULT);
    let locks = Locks {
        here: here.as_ref(),
        there: there.as_ref(),
    };
    let source = unlock(&saved, place, &clock)?;
    let copy = OtherCopy::open(&saved.file, Credential::Key(&key())).unwrap();
    let keep_ids = new_ids.is_none();
    let random = new_ids.map_or(vec![], items);
    // The core takes an id and then the nonces of its entry, so a case has one that is locked.
    let random: Vec<_> = random.iter().chain(&nonces).flat_map(raw).collect();
    // The same without opening the source as a vault, as for a backup.
    let mut other_target = unlock(&target_saved, (target.id(), target.device()), &clock)?;
    clock.env.random = random.clone();
    let from_copy = copy.copy_to(
        &mut clock.env,
        &mut other_target,
        ids.as_deref(),
        with_trash,
        keep_ids,
        locks,
    );
    clock.env.random = random;
    let copied = source.copy_to(
        &mut clock.env,
        &mut target,
        ids.as_deref(),
        with_trash,
        keep_ids,
        locks,
    );
    assert_eq!(from_copy, copied);
    let copied = copied?;
    assert!(target.list() == other_target.list());
    assert!(clock.env.random.is_empty(), "random bytes are left");
    let after = contents(&mut target, Some(&target_saved), &mut clock.env);
    let mut expect = changes(&before, &after);
    let id = |id: &EntryId| hex(&id.0);
    let pairs = copied.entries.iter().map(|(from, to)| [id(from), id(to)]);
    expect["copied"] = json!(pairs.collect::<Vec<_>>());
    expect["left"] = copied.refused.iter().map(id).collect();
    expect["conflicts"] = copied.conflicts.iter().map(id).collect();
    Ok(expect)
}

fn prf_bytes(results: Option<y3p_core::PrfResults>) -> Vec<String> {
    let Some(results) = results else {
        return vec![];
    };
    std::iter::once(results.first)
        .chain(results.second)
        .map(|part| hex(&**part))
        .collect()
}

fn site_ceremony(fields: &mut Fields) -> Result<Json, Error> {
    use y3p_core::{
        AppCeremony, BrowserCeremony, Ceremony, NewSitePasskey, PrfInputs, SiteRequest,
    };

    let Opened {
        mut vault,
        saved,
        mut clock,
        ..
    } = open(fields);
    let verified = flag(fields, "verified");
    let rp = text(&take(fields, "rp_id"));
    // Only for an app, which has no origin, and only for a browser, which gives no challenge.
    let certificate = fields.remove("certificate").map(|hash| raw(&hash));
    let is_browser = fields.contains_key("create_hash");
    let [origin, top] = ["origin", "top_origin"].map(|name| fields.remove(name));
    let [create, sign_in] = if is_browser {
        ["create_hash", "sign_in_hash"]
    } else {
        ["create", "sign_in"]
    }
    .map(|name| raw(&take(fields, name)));
    let inputs: Vec<_> = items(take(fields, "prf")).iter().map(raw).collect();
    let open_vault_verifies = flag(fields, "open_vault_verifies");
    let backed_up = flag(fields, "backed_up");
    let prf = inputs.first().map(|first| PrfInputs {
        first,
        second: inputs.get(1).map(Vec::as_slice),
    });
    let request = |given| {
        if let Some(certificate) = &certificate {
            assert!(!is_browser && origin.is_none() && top.is_none());
            return SiteRequest::linked_app(AppCeremony {
                rp_id: &rp,
                challenge: given,
                certificate: certificate[..].try_into().unwrap(),
                open_vault_verifies,
                backed_up,
                prf,
            });
        }
        let origin = origin.as_ref().unwrap().as_str().unwrap();
        if is_browser {
            assert!(top.is_none());
            return SiteRequest::known_browser(BrowserCeremony {
                rp_id: &rp,
                origin,
                client_data_hash: given.try_into().unwrap(),
                open_vault_verifies,
                backed_up,
                prf,
            });
        }
        (&Ceremony {
            rp_id: &rp,
            challenge: given,
            origin,
            top_origin: top.as_ref().unwrap().as_str(),
            open_vault_verifies,
            backed_up,
            prf,
        })
            .into()
    };
    let user = NewSitePasskey {
        user_handle: &raw(&take(fields, "user_handle")),
        user_name: &text(&take(fields, "user_name")),
        display_name: &text(&take(fields, "display_name")),
    };
    let mut random = raw(&take(fields, "random"));
    let signing = random.split_off(96);
    clock.env.random = random;
    let lock = verified.then(|| Approval::for_tests(&vault).into_lock());
    let (id, created) = vault.create_site_passkey(
        &mut clock.env,
        vec![],
        request(&create),
        &user,
        lock.as_ref(),
    )?;
    assert!(clock.env.random.is_empty());
    let after = contents(&mut vault, Some(&saved), &mut clock.env);
    let stored = &after.shared["3"][0][1]["3"];
    let vault = unlock(&after.sealed.unwrap(), (vault.id(), vault.device()), &clock)?;
    clock.env.random = signing;
    let proof = verified.then(|| Approval::for_tests(&vault).into_lock());
    let signed = vault.sign_in(&mut clock.env, id, request(&sign_in), proof.as_ref())?;
    assert!(clock.env.random.is_empty());
    let exported = vault
        .export_site_passkeys(Approval::for_tests(&vault), &[id])?
        .pop()
        .unwrap()?;
    Ok(json!({
        "id": hex(&id.0), "secret": stored["17"][2][0][1], "info": stored["257"][2],
        "create": {
            "credential_id": hex(&created.credential_id), "client_data": hex(&created.client_data),
            "authenticator_data": hex(&created.authenticator_data), "public_key": hex(&created.public_key),
            "attestation_object": hex(&created.attestation_object), "prf": prf_bytes(created.prf),
        },
        "sign_in": {
            "credential_id": hex(&signed.credential_id), "client_data": hex(&signed.client_data),
            "authenticator_data": hex(&signed.authenticator_data), "user_handle": hex(&signed.user_handle),
            "signature": hex(&signed.signature), "prf": prf_bytes(signed.prf),
        },
        "export": {
            "info": passkey_info(&exported.info), "private_key": hex(&exported.private_key),
            "prf_secret": exported.prf_secret.map(|secret| hex(&secret)), "counts_by_time": exported.counts_by_time,
        },
    }))
}
