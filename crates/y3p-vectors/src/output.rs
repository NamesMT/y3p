//! Writes JSON in a fixed form: what is short stays on one line, and everything is ASCII, so
//! that no editor can change the text of a password.

use std::fmt::Write;

use serde_json::{Map, Value as Json};
use y3p_core::cbor::Value;

/// The longest line, unless one string is longer.
const LINE: usize = 110;

/// The names of the fields, in the order in which a reader needs them.
#[rustfmt::skip]
const FIELDS: &[&str] = &[
    "format", "cases", "name", "input", "expect", "error",
    // Parts of long values.
    "repeat", "times", "file_of", "start", "end",
    // What something belongs to, what it is made from, and random values.
    "min_reader", "vault_key", "lock_key", "place", "from_storage", "type", "slot_id", "vault_id", "tick", "device_id",
    "purpose", "sequence", "random", "password_random", "password", "secret_key", "recovery_code",
    "setting", "hash_salt", "slot_salt", "file_salt", "salt", "nonce", "nonces", "slots", "contents",
    "plain", "cbor", "value", "unlocked_vault", "text", "utf16", "secret", "algorithm", "digits",
    "period", "shared", "id", "time_ms", "a", "b", "a_slots", "b_slots", "files", "list", "other",
    "history", "old", "new", "common",
    "address", "path_style", "bucket", "folder", "listed", "continuation", "region", "key_id",
    "method", "url", "headers", "body",
    // An open vault, the files around it, and what happens to it.
    "do", "vault", "source", "stored_as", "padding", "mark", "removed", "last_finished", "storage_ms", "clock_wrong",
    "last_right", "passed_ms", "latest_dates", "last_tick", "stored", "backup", "new_id", "answers",
    "wanted", "known", "slots_fingerprint", "copy", "copy_lock_key", "source_lock_key", "picks", "ids", "new_ids", "with_trash", "device_name",
    "new_vault", "add", "import", "find", "change", "pick", "clear", "trash", "restore", "erase",
    "rename_vault", "rename_device", "change_password", "new_kit", "look_up_kit", "remove_device", "lock", "unlock", "show",
    "old_slots", "changes", "field", "fields", "version", "shown", "keep",
    // Results, after the steps on the way.
    "counter", "mac", "offset", "number", "hashed", "checksum", "info", "header", "hash",
    "root", "wrap", "check", "aad", "wrapped_keys", "key", "body_key", "code", "seconds_left",
    "kit_id", "slot", "local_secret", "sealed_key", "sealed_lock_key", "file", "fingerprint", "content_digest", "password_bytes",
    "order", "covers", "joined", "current", "replaced", "conflict", "merged", "merged_slots",
    "outcome", "asked", "reports", "save", "repeats", "notes", "kit", "found", "versions", "upload",
    "next", "notice", "same", "same_name", "repeated", "differences", "here", "can_take",
    "earlier", "unknown_in", "important", "others", "copied", "left", "conflicts", "not_removed", "read_only",
    "old_password", "old_kit", "object_key", "canonical", "to_sign", "signature", "authorization",
    "rp_id", "origin", "top_origin", "certificate", "user_handle", "user_name", "display_name", "verified", "open_vault_verifies", "backed_up", "prf",
    "create", "create_hash", "sign_in", "sign_in_hash", "export", "credential_id", "client_data", "authenticator_data",
    "attestation_object", "public_key", "private_key", "prf_secret", "counts_by_time",
];

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A CBOR value in the notation of the vectors.
pub fn json(value: &Value) -> Json {
    match value {
        Value::Uint(number) => number.to_string().into(),
        Value::Bytes(bytes) => format!("h:{}", hex(bytes)).into(),
        Value::Text(text) => format!("t:{text}").into(),
        Value::Array(items) => items.iter().map(json).collect(),
        Value::Map(pairs) => {
            let pairs = pairs.iter();
            Json::Object(
                pairs
                    .map(|(key, value)| (key.to_string(), json(value)))
                    .collect(),
            )
        }
        Value::Bool(bool) => (*bool).into(),
        Value::Null => Json::Null,
    }
}

/// The text of a whole file.
pub fn text(json: &Json) -> String {
    let mut out = String::new();
    write(json, 0, &mut out);
    out.push('\n');
    out
}

/// The pairs of an object in the order of [`FIELDS`], or of a CBOR map by its keys.
fn in_order(object: &Map<String, Json>) -> Vec<(&String, &Json)> {
    let mut pairs: Vec<_> = object.iter().collect();
    pairs.sort_by_key(|(name, _)| {
        let field = FIELDS.iter().position(|field| field == name);
        field.map_or_else(
            || name.parse::<u64>().expect(name),
            |at| at.try_into().unwrap(),
        )
    });
    pairs
}

fn write(json: &Json, depth: usize, out: &mut String) {
    let line = one_line(json);
    let (open, parts, close) = match json {
        Json::Array(items) => ('[', items.iter().map(|item| (None, item)).collect(), ']'),
        Json::Object(pairs) => {
            let pairs = in_order(pairs).into_iter();
            (
                '{',
                pairs.map(|(key, part)| (Some(key), part)).collect(),
                '}',
            )
        }
        _ => (' ', vec![], ' '),
    };
    // The list of cases always has one case after the other.
    if depth > 0 && line.len() + 2 * depth <= LINE || parts.is_empty() {
        out.push_str(&line);
        return;
    }
    out.push(open);
    for (at, (key, part)) in parts.iter().enumerate() {
        out.push_str(if at == 0 { "\n" } else { ",\n" });
        out.push_str(&"  ".repeat(depth + 1));
        if let Some(key) = key {
            write!(out, "{}: ", string(key)).unwrap();
        }
        write(part, depth + 1, out);
    }
    out.push('\n');
    out.push_str(&"  ".repeat(depth));
    out.push(close);
}

fn one_line(json: &Json) -> String {
    match json {
        Json::String(text) => string(text),
        Json::Array(items) => {
            let items: Vec<_> = items.iter().map(one_line).collect();
            format!("[{}]", items.join(", "))
        }
        Json::Object(pairs) if pairs.is_empty() => "{}".to_owned(),
        Json::Object(pairs) => {
            let pairs = in_order(pairs).into_iter();
            let pairs: Vec<_> = pairs
                .map(|(key, part)| format!("{}: {}", string(key), one_line(part)))
                .collect();
            format!("{{ {} }}", pairs.join(", "))
        }
        _ => json.to_string(),
    }
}

fn string(text: &str) -> String {
    let mut out = String::new();
    for char in Json::from(text).to_string().chars() {
        if char.is_ascii() && char != '\u{7f}' {
            out.push(char);
        } else {
            for unit in char.encode_utf16(&mut [0; 2]) {
                write!(out, "\\u{unit:04x}").unwrap();
            }
        }
    }
    out
}
