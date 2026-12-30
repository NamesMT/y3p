//! How the vectors write bytes and CBOR values in JSON: vectors/README.md explains it. The
//! test in `crates/y3p-core/tests/vectors.rs` uses this file too, and so do the seeds in
//! `crates/y3p-core/fuzz/src/vectors.rs`.

use serde_json::Value as Json;
use y3p_core::cbor::Value;

/// Bytes from hex digits.
pub fn unhex(digits: &str) -> Vec<u8> {
    assert!(digits.len().is_multiple_of(2), "half a byte: {digits}");
    (0..digits.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&digits[at..at + 2], 16).unwrap())
        .collect()
}

/// Bytes as a hex string, or in parts. `file` gives the file of another case by its name.
pub fn bytes(json: &Json, file: &dyn Fn(&str) -> Vec<u8>) -> Vec<u8> {
    let number = |json: &Json| usize::try_from(json.as_u64().unwrap()).unwrap();
    match json {
        Json::String(digits) => unhex(digits),
        Json::Array(parts) => parts.iter().flat_map(|part| bytes(part, file)).collect(),
        Json::Object(part) if part.contains_key("repeat") => {
            unhex(part["repeat"].as_str().unwrap()).repeat(number(&part["times"]))
        }
        Json::Object(part) => {
            let file = file(part["file_of"].as_str().unwrap());
            file[number(&part["start"])..number(&part["end"])].to_vec()
        }
        _ => panic!("not bytes: {json}"),
    }
}

/// A CBOR value.
pub fn value(json: &Json) -> Value {
    match json {
        Json::Null => Value::Null,
        Json::Bool(bool) => Value::Bool(*bool),
        Json::Array(items) => Value::Array(items.iter().map(value).collect()),
        Json::Object(pairs) => {
            let pairs = pairs.iter();
            Value::Map(
                pairs
                    .map(|(key, json)| (key.parse().unwrap(), value(json)))
                    .collect(),
            )
        }
        Json::String(text) => match text.split_once(':') {
            Some(("h", digits)) => Value::Bytes(unhex(digits)),
            Some(("t", text)) => Value::Text(text.to_owned()),
            _ => Value::Uint(text.parse().unwrap()),
        },
        Json::Number(_) => panic!("numbers in CBOR values are strings: {json}"),
    }
}
