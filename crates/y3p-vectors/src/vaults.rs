//! Short ways to write an open vault and the files around it, for the areas that
//! [`run`](crate::run) runs.

use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};

use crate::cases::with;
use crate::contents::{device_id, encoded};
use crate::output::hex;
use crate::run::fingerprint_of;
use crate::slots::{PREFIX, slot};

/// The id of a device outside of CBOR values.
pub fn id(device: &str) -> String {
    hex(&device_id(device).0)
}

/// The id of an entry outside of CBOR values, from `h:...`.
pub fn plain(id: &Json) -> &str {
    id.as_str().unwrap().strip_prefix("h:").unwrap()
}

/// Notes with a last tick and a latest date.
pub fn notes_at(last_tick: u64, latest_date: u64) -> Json {
    json!({
        "1": [], "2": [], "3": last_tick.to_string(), "4": latest_date.to_string(),
    })
}

/// The notes with this at a key.
pub fn note(notes: Json, key: &str, value: Json) -> Json {
    with(notes, json!({ key: value }))
}

/// A file in parts. The salt is one byte.
pub fn file(device: &str, sequence: u64, salt: u8, shared: &Json, notes: &Json) -> Json {
    json!({
        "device_id": id(device),
        "sequence": sequence.to_string(),
        "salt": hex(&[salt]),
        "shared": shared,
        "notes": notes,
    })
}

/// `h:` and the short fingerprint of a file in parts.
pub fn short(file: &Json) -> Json {
    format!("h:{}", hex(&whole(file)[..8])).into()
}

/// The fingerprint of a file in parts, also with what is saved beside it.
fn whole(file: &Json) -> [u8; 32] {
    let mut file = file.clone();
    for more in ["mark", "removed", "last_finished"] {
        file.as_object_mut().unwrap().remove(more);
    }
    fingerprint_of(&file)
}

/// An upload for notes 1.
pub fn upload(file: &Json) -> Json {
    json!([file["sequence"], short(file), file["notes"]["3"]])
}

/// A record for notes 2, as a file is remembered.
pub fn known(file: &Json) -> Json {
    let device = format!("h:{}", file["device_id"].as_str().unwrap());
    let notes = &file["notes"];
    json!([
        device,
        file["sequence"],
        short(file),
        notes["4"],
        notes["1"]
    ])
}

/// The same for a backup that was restored.
pub fn known_backup(file: &Json) -> Json {
    let mut record = known(file);
    record[1] = "0".into();
    record
}

/// An upload that no file here is.
pub fn made_up(sequence: u64, byte: u8, last_tick: u64) -> Json {
    let short = format!("h:{}", hex(&[byte; 8]));
    json!([sequence.to_string(), short, last_tick.to_string()])
}

/// The slots of a file that names none: they open with nothing.
pub fn small_slots() -> Vec<u8> {
    [password_slot("A", 1, 0), empty_kit("A", 1)].concat()
}

/// A password slot that no password opens.
pub fn password_slot(device: &str, tick: u64, fill: u8) -> Vec<u8> {
    let contents = [&[1][..], &[fill; 152]].concat();
    slot(1, 0, tick, device_id(device).0, &contents)
}

/// A password slot of a later version, with these contents.
pub fn later_password(device: &str, tick: u64, contents: &[u8]) -> Vec<u8> {
    slot(1, 0, tick, device_id(device).0, contents)
}

pub fn empty_kit(device: &str, tick: u64) -> Vec<u8> {
    slot(2, 0, tick, device_id(device).0, &[])
}

/// A recovery slot that no kit opens.
pub fn kit_slot(device: &str, tick: u64, fill: u8) -> Vec<u8> {
    slot(2, 0, tick, device_id(device).0, &[fill; 136])
}

pub fn with_slots(file: Json, slots: &[Vec<u8>]) -> Json {
    with(file, json!({ "slots": hex(&slots.concat()) }))
}

/// The content digest of a file in parts (section 9 of format.md).
pub fn digest(file: &Json) -> [u8; 32] {
    let slots = match file.get("slots") {
        Some(slots) => crate::notation::unhex(slots.as_str().unwrap()),
        None => small_slots(),
    };
    Sha256::digest([PREFIX, b"digest", &encoded(&file["shared"]), &slots].concat()).into()
}

/// Notes 7 for this file.
pub fn uploaded(file: &Json) -> Json {
    json!([file["sequence"], format!("h:{}", hex(&digest(file)))])
}

/// Shared contents with the marks of removed devices: `(device, sequence, date)`. The short
/// fingerprints are made up.
pub fn with_marks(shared: &Json, marks: &[(&str, u64, u64)]) -> Json {
    let mut shared = shared.clone();
    for (device, sequence, date) in marks {
        let short = if *sequence == 0 { [0; 8] } else { [0x77; 8] };
        let value = json!([
            sequence.to_string(),
            format!("h:{}", hex(&short)),
            date.to_string(),
        ]);
        set_device(&mut shared, device, "4", json!(["2", value]));
    }
    shared
}

/// Puts a field into the record of a device.
pub fn set_device(shared: &mut Json, device: &str, field: &str, value: Json) {
    let id: Json = format!("h:{}", id(device)).into();
    let devices = shared["2"].as_array_mut().unwrap();
    let at = devices.iter().position(|record| record[0] == id);
    let at = at.unwrap_or_else(|| {
        devices.push(json!([id, {}]));
        devices.sort_by_key(|record| record[0].to_string());
        devices.iter().position(|record| record[0] == id).unwrap()
    });
    devices[at][1][field] = value;
}

/// Shared contents in which only an unknown setting has a stamp: enough to see that a file was
/// merged.
pub fn tag(field: u64, at: &str) -> Json {
    let mut shared = crate::contents::empty();
    shared["1"][field.to_string()] = crate::contents::single(at, true.into());
    shared
}
