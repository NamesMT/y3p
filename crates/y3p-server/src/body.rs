//! Reading the body of a request, never more of it than its limit.

use axum::body::{Body, HttpBody};
use http_body_util::BodyExt;
use serde::{Deserialize, Deserializer, de::DeserializeOwned};

use crate::Error;

/// How much of a refused body is read and dropped. A connection that closes before the
/// client has sent everything can lose the answer.
const DROPPED: usize = 8 * 1024 * 1024;

/// Reads the whole body. The limit counts while it comes in.
pub(crate) async fn read(body: &mut Body, limit: usize) -> Result<Vec<u8>, Error> {
    let said = usize::try_from(body.size_hint().lower()).unwrap_or(usize::MAX);
    if said > limit {
        return Err(Error::TooLarge);
    }
    let mut bytes = Vec::new();
    while let Some(frame) = body.frame().await {
        // The connection broke, or the parts of the body have a wrong form.
        let frame = frame.map_err(|_| Error::Invalid)?;
        if let Some(data) = frame.data_ref() {
            if data.len() > limit.saturating_sub(bytes.len()) {
                return Err(Error::TooLarge);
            }
            bytes.extend_from_slice(data);
        }
    }
    Ok(bytes)
}

/// Reads what is left of a body that nobody needs.
pub(crate) async fn drop_rest(body: &mut Body) {
    let mut left = DROPPED;
    while let Some(Ok(frame)) = body.frame().await {
        left = left.saturating_sub(frame.data_ref().map_or(0, |data| data.len()));
        if left == 0 {
            break;
        }
    }
}

/// Reads an object. Unknown, missing and doubled keys are errors.
pub(crate) fn json<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Error> {
    // `serde_json` would also take an array with the values in their order.
    let first = bytes.iter().find(|byte| !byte.is_ascii_whitespace());
    if first != Some(&b'{') {
        return Err(Error::Invalid);
    }
    serde_json::from_slice(bytes).map_err(|_| Error::Invalid)
}

/// A key that can be missing, but not `null`.
pub(crate) fn there<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    String::deserialize(from).map(Some)
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    struct Two {
        a: String,
        #[serde(default, deserialize_with = "super::there")]
        b: Option<String>,
    }

    #[test]
    fn json_has_only_what_is_known() {
        for text in [r#"{"a":"1"}"#, r#" {"b":"2","a":"1"} "#] {
            assert!(super::json::<Two>(text.as_bytes()).is_ok(), "{text}");
        }
        for text in [
            "",
            "{}",
            r#"["1","2"]"#,
            r#"{"b":"2"}"#,
            r#"{"a":"1","b":null}"#,
            r#"{"a":1}"#,
            r#"{"a":"1","c":"3"}"#,
            r#"{"a":"1","a":"1"}"#,
            r#"{"a":"1"}{}"#,
            "{\"a\":\"\u{0}\"}",
        ] {
            assert!(super::json::<Two>(text.as_bytes()).is_err(), "{text}");
        }
        assert!(super::json::<Two>(b"{\"a\":\"\xff\"}").is_err());
    }
}
