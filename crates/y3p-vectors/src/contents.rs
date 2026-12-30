//! Short ways to write contents of a vault, in the notation of the vectors. Stamps and lists
//! look as in merging.md: `A:5`, and `A:5 B:7` for the list `{A:5, B:7}`.

use serde_json::{Value as Json, json};
use y3p_core::cbor::{Value, decode, encode};
use y3p_core::{DeviceId, Notes, Shared, decode_body, encode_body};

use crate::notation::value;
use crate::output;

/// The first byte of the id of a device, which is that byte 8 times.
fn first_byte(device: &str) -> u8 {
    match device {
        "A" => 0xa1,
        "B" => 0xb1,
        "C" => 0xc1,
        "D" => 0xd1,
        "N" => 0xf1,
        _ => panic!("no device {device}"),
    }
}

pub fn device_id(device: &str) -> DeviceId {
    DeviceId([first_byte(device); 8])
}

pub fn device(device: &str) -> Json {
    bytes(first_byte(device), 8)
}

/// One byte, many times.
pub fn bytes(byte: u8, count: usize) -> Json {
    format!("h:{}", output::hex(&vec![byte; count])).into()
}

pub fn text(text: &str) -> Json {
    format!("t:{text}").into()
}

pub fn uint(number: u64) -> Json {
    number.to_string().into()
}

fn split(stamp: &str) -> (Json, Json) {
    let (name, tick) = stamp.split_once(':').unwrap();
    (device(name), tick.into())
}

pub fn stamp(stamp: &str) -> Json {
    let (device, tick) = split(stamp);
    json!([tick, device])
}

pub fn list(stamps: &str) -> Json {
    let pairs = stamps.split_whitespace().map(|stamp| {
        let (device, tick) = split(stamp);
        json!([device, tick])
    });
    pairs.collect()
}

pub fn single(at: &str, value: Json) -> Json {
    json!(["0", stamp(at), value])
}

/// Versions are `(stamp, value, seen list)`.
pub fn history<const N: usize>(cleared: &str, versions: [(&str, Json, &str); N]) -> Json {
    let versions = versions.map(|(at, value, seen)| json!([stamp(at), value, list(seen)]));
    json!(["1", list(cleared), versions.to_vec()])
}

pub fn mark(value: Json) -> Json {
    json!(["2", value])
}

/// Items are `(key, stamp, value)`.
pub fn items<const N: usize>(items: [(Json, &str, Json); N]) -> Json {
    let items = items.map(|(key, at, value)| json!([key, stamp(at), value]));
    json!(["3", items.to_vec()])
}

pub fn record<const N: usize>(fields: [(u64, Json); N]) -> Json {
    let fields = fields.into_iter();
    Json::Object(
        fields
            .map(|(number, field)| (number.to_string(), field))
            .collect(),
    )
}

pub fn entry(kind: u64, included: &str, record: Json) -> Json {
    json!({ "1": uint(kind), "2": list(included), "3": record })
}

pub fn trashed(entry: Json, date: u64, included: &str) -> Json {
    set(&entry, "/4", json!([uint(date), list(included)]))
}

/// The smallest shared contents that a file can have.
pub fn empty() -> Json {
    json!({ "1": {}, "2": [], "3": [], "4": [] })
}

/// Shared contents with these entries and erased entries.
pub fn shared<const N: usize, const M: usize>(
    entries: [(&Json, Json); N],
    erased: [(&Json, &str); M],
) -> Json {
    let mut contents = empty();
    contents["3"] = entries
        .map(|(id, entry)| json!([id, entry]))
        .to_vec()
        .into();
    contents["4"] = erased
        .map(|(id, stamps)| json!([id, list(stamps)]))
        .to_vec()
        .into();
    contents
}

/// Notes of a device that knows nothing.
pub fn notes() -> Json {
    json!({ "1": [], "2": [], "3": "0", "4": "0" })
}

/// A copy with a new value at this place, for example `/3/0/1`. Adds it if there is none.
pub fn set(json: &Json, place: &str, new: Json) -> Json {
    let mut json = json.clone();
    let (parent, key) = place.rsplit_once('/').unwrap();
    match json.pointer_mut(parent).expect(place) {
        Json::Object(pairs) => {
            pairs.insert(key.to_owned(), new);
        }
        Json::Array(items) => match items.get_mut(key.parse::<usize>().unwrap()) {
            Some(item) => *item = new,
            None => items.push(new),
        },
        _ => panic!("nothing can be at {place}"),
    }
    json
}

pub fn remove(json: &Json, place: &str) -> Json {
    let mut json = json.clone();
    let (parent, key) = place.rsplit_once('/').unwrap();
    let pairs = json.pointer_mut(parent).and_then(Json::as_object_mut);
    pairs.unwrap().remove(key).expect(place);
    json
}

pub fn encoded(json: &Json) -> Vec<u8> {
    encode(&value(json)).unwrap().to_vec()
}

/// A device that no contents name, for bodies that only carry shared contents.
const NOBODY: DeviceId = DeviceId([0; 8]);

pub fn read_shared(contents: &Json) -> Shared {
    let body = encoded(&set(contents, "/5", notes()));
    match decode_body(&body, 1, NOBODY) {
        Ok((shared, _)) => shared,
        Err(error) => panic!("{error:?}: {contents}"),
    }
}

pub fn write_shared(shared: &Shared) -> Json {
    let body = encode_body(shared, &Notes::default(), NOBODY).unwrap();
    let Some(mut pairs) = decode(&body).unwrap().into_map() else {
        panic!("a body is a map");
    };
    pairs.retain(|(key, _)| *key != 5);
    output::json(&Value::Map(pairs))
}
