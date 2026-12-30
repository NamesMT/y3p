//! JSON from files that may be hostile, or hold secrets.

use std::ops::Deref;

use serde_json::Value;
use zeroize::Zeroize;

use crate::found::Error;

/// The files of other apps have at most 5 levels.
const MAX_DEPTH: usize = 16;
/// A backup with 2,000 entries has less than a third of this.
const MAX_VALUES: usize = 250_000;

/// A value whose texts are wiped.
pub(crate) struct Json(Value);

impl Deref for Json {
    type Target = Value;

    fn deref(&self) -> &Value {
        &self.0
    }
}

impl Drop for Json {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

/// If a key is there twice, the last one counts.
///
/// `serde_json` does not wipe everything: texts with escapes leave copies while it reads, and
/// so does a damaged file.
pub(crate) fn read(text: &[u8]) -> Result<Json, Error> {
    check_size(text)?;
    match serde_json::from_slice(text) {
        Ok(value) => Ok(Json(value)),
        Err(_) => Err(Error::Damaged),
    }
}

/// `null` is the same as nothing.
pub(crate) fn present<'a>(object: &'a Value, key: &str) -> Option<&'a Value> {
    object.get(key).filter(|value| !value.is_null())
}

/// Empty if it is missing. `None` if it is no text.
pub(crate) fn text<'a>(object: &'a Value, key: &str) -> Option<&'a str> {
    present(object, key).map_or(Some(""), Value::as_str)
}

/// Before reading, because one byte of the file can become a value of many bytes.
fn check_size(text: &[u8]) -> Result<(), Error> {
    let (mut depth, mut values) = (0_usize, 0_usize);
    let (mut in_text, mut is_escaped) = (false, false);
    for byte in text {
        if in_text {
            match byte {
                _ if is_escaped => is_escaped = false,
                b'\\' => is_escaped = true,
                b'"' => in_text = false,
                _ => {}
            }
            continue;
        }
        match byte {
            b'"' => in_text = true,
            b'[' | b'{' => depth = depth.saturating_add(1),
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        // One of these stands before every value but the outermost.
        if matches!(byte, b'[' | b'{' | b',') {
            values = values.saturating_add(1);
        }
        if depth > MAX_DEPTH {
            return Err(Error::Damaged);
        }
        if values > MAX_VALUES {
            return Err(Error::TooLarge);
        }
    }
    Ok(())
}

/// The names of fields stay: they are not secret.
fn wipe(value: &mut Value) {
    match value {
        Value::String(text) => text.zeroize(),
        Value::Array(values) => values.iter_mut().for_each(wipe),
        Value::Object(fields) => fields.values_mut().for_each(wipe),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{read, wipe};
    use crate::Error;
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    #[test]
    fn at_most_16_levels() {
        let nested = |open: &str, close: &str, depth| {
            let text = format!("{}1{}", open.repeat(depth), close.repeat(depth));
            read(text.as_bytes()).map(|_| ())
        };
        for (open, close) in [("[", "]"), ("{\"a\":", "}"), ("[2,", "]")] {
            assert_eq!(nested(open, close, 16), Ok(()));
            assert_eq!(nested(open, close, 17), Err(Error::Damaged));
            assert_eq!(nested(open, close, 1_000_000), Err(Error::Damaged));
        }
        // Next to each other they are not deep.
        assert!(read(format!("[{}1]", "[],{},".repeat(100)).as_bytes()).is_ok());
    }

    #[test]
    fn at_most_250_000_values() {
        for (count, wanted) in [(250_000, Ok(())), (250_001, Err(Error::TooLarge))] {
            let list = format!("[{}]", vec!["0"; count].join(","));
            assert_eq!(read(list.as_bytes()).map(|_| ()), wanted);
            let object = format!("{{{}}}", vec!["\"\":0"; count].join(","));
            assert_eq!(read(object.as_bytes()).map(|_| ()), wanted);
        }
        let empty_lists = format!("[{}]", vec!["[]"; 125_001].join(","));
        assert!(matches!(read(empty_lists.as_bytes()), Err(Error::TooLarge)));
    }

    #[test]
    fn what_stands_in_a_text_does_not_count() {
        for text in ["[".repeat(20), "{\",\\\"[".repeat(300_000), "\\".repeat(7)] {
            let read = read(json!([text, [1]]).to_string().as_bytes()).unwrap();
            assert_eq!(read[0], text);
        }
    }

    #[test]
    fn anything_else_is_damaged() {
        for text in [
            &b""[..],
            b" ",
            b"{",
            b"[1,]",
            b"[1] x",
            b"[\"\xff\"]",
            b"[\"\\ud800\"]",
            b"[NaN]",
            b"]]]][",
        ] {
            assert!(matches!(read(text), Err(Error::Damaged)), "{text:?}");
        }
    }

    #[test]
    fn texts_are_wiped() {
        let mut value = json!({ "secret": ["GEZDGNBV", { "name": "Northwind" }], "digits": 6 });
        wipe(&mut value);
        assert_eq!(
            value,
            json!({ "secret": ["", { "name": "" }], "digits": 6 })
        );
    }
}
